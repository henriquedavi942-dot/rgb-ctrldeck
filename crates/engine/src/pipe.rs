//! Servidor Named Pipe restrito exclusivamente ao SID do usuário atual.

use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::FromRawHandle;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rgb_ctrldeck_core::{IpcRequest, IpcResponse, PIPE_NAME};
use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FlushFileBuffers, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{PCWSTR, PWSTR};

use crate::logger::RollingLogger;
use crate::worker::EngineState;

const PIPE_BUFFER_SIZE: u32 = 16 * 1024;

/// Obtém o SID do usuário atual em formato string (`S-1-5-...`).
fn current_user_sid_string() -> Result<String, String> {
    let mut token = HANDLE::default();
    // SAFETY: GetCurrentProcess() retorna pseudo-handle válido; `token` é ponteiro local válido.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)
            .map_err(|e| format!("OpenProcessToken falhou: {e}"))?;
    }

    let result = (|| -> Result<String, String> {
        let mut needed: u32 = 0;
        // SAFETY: chamada com buffer nulo apenas consulta o tamanho necessário em `needed`.
        let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut needed) };
        if needed == 0 {
            return Err("GetTokenInformation retornou tamanho zero".to_string());
        }

        if (needed as usize) < std::mem::size_of::<TOKEN_USER>() {
            return Err("Buffer TOKEN_USER menor que o mínimo esperado".to_string());
        }

        // Alocação alinhada em 8 bytes (align_of::<u64>() >= align_of::<TOKEN_USER>() em x64).
        let word_count = (needed as usize).div_ceil(std::mem::size_of::<u64>());
        let mut buf = vec![0u64; word_count];
        // SAFETY: `buf` tem pelo menos `needed` bytes alocados e alinhados para TOKEN_USER.
        unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                Some(buf.as_mut_ptr().cast()),
                needed,
                &mut needed,
            )
            .map_err(|e| format!("GetTokenInformation falhou: {e}"))?;
        }

        // SAFETY: buffer alinhado a 8 bytes e preenchido com sucesso por GetTokenInformation.
        let token_user = unsafe { &*(buf.as_ptr() as *const TOKEN_USER) };
        let mut sid_pwstr = PWSTR::null();
        // SAFETY: `token_user.User.Sid` pertence ao buffer `buf` vivo neste escopo.
        unsafe {
            ConvertSidToStringSidW(token_user.User.Sid, &mut sid_pwstr)
                .map_err(|e| format!("ConvertSidToStringSidW falhou: {e}"))?;
        }
        // SAFETY: `sid_pwstr` é uma string UTF-16 terminada em NUL alocada por LocalAlloc;
        // LocalFree é chamado sempre, mesmo se a conversão UTF-16 falhar.
        unsafe {
            let res = sid_pwstr
                .to_string()
                .map_err(|e| format!("SID UTF-16 inválido: {e}"));
            let _ = LocalFree(HLOCAL(sid_pwstr.0.cast()));
            res
        }
    })();

    // SAFETY: fecha o handle aberto por OpenProcessToken em todos os caminhos.
    unsafe {
        let _ = CloseHandle(token);
    }
    result
}

/// Cria SECURITY_DESCRIPTOR com DACL protegida concedendo acesso total somente ao SID do usuário.
struct OwnedSecurityDescriptor(PSECURITY_DESCRIPTOR);

impl OwnedSecurityDescriptor {
    fn for_current_user() -> Result<Self, String> {
        let sid = current_user_sid_string()?;
        // D:P = DACL protegida (não herda permissões amplas).
        // (A;;GA;;;<SID>) = Allow Generic All apenas ao usuário atual.
        let sddl = format!("D:P(A;;GA;;;{sid})\0");
        let sddl_wide: Vec<u16> = sddl.encode_utf16().collect();
        let mut sd = PSECURITY_DESCRIPTOR::default();

        // SAFETY: `sddl_wide` termina em NUL; `sd` será liberado por LocalFree no Drop.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl_wide.as_ptr()),
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
            .map_err(|e| format!("Falha ao construir DACL do named pipe: {e}"))?;
        }
        Ok(Self(sd))
    }
}

impl Drop for OwnedSecurityDescriptor {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            // SAFETY: ponteiro retornado por ConvertStringSecurityDescriptorToSecurityDescriptorW.
            unsafe {
                let _ = LocalFree(HLOCAL(self.0.0));
            }
        }
    }
}

/// Loop do servidor Named Pipe em thread dedicada.
pub fn run_pipe_server(
    state: Arc<EngineState>,
    logger: Arc<RollingLogger>,
    stop_flag: Arc<AtomicBool>,
    on_shutdown: Arc<dyn Fn() + Send + Sync>,
) {
    run_pipe_server_on(PIPE_NAME, state, logger, stop_flag, on_shutdown);
}

fn create_pipe_instance(
    pipe_wide: &[u16],
    sd: &OwnedSecurityDescriptor,
    first_instance: bool,
) -> HANDLE {
    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0.0,
        bInheritHandle: false.into(),
    };
    let open_mode = if first_instance {
        PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE
    } else {
        PIPE_ACCESS_DUPLEX
    };
    // SAFETY: `pipe_wide` é UTF-16 terminado em NUL; `sa` vive durante a chamada.
    unsafe {
        CreateNamedPipeW(
            PCWSTR(pipe_wide.as_ptr()),
            open_mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            4,
            PIPE_BUFFER_SIZE,
            PIPE_BUFFER_SIZE,
            0,
            Some(&sa),
        )
    }
}

fn run_pipe_server_on(
    pipe_name: &str,
    state: Arc<EngineState>,
    logger: Arc<RollingLogger>,
    stop_flag: Arc<AtomicBool>,
    on_shutdown: Arc<dyn Fn() + Send + Sync>,
) {
    let pipe_wide: Vec<u16> = pipe_name.encode_utf16().chain(std::iter::once(0)).collect();
    let sd = match OwnedSecurityDescriptor::for_current_user() {
        Ok(s) => s,
        Err(e) => {
            logger.log("ERROR", &format!("Named pipe abortado: {e}"));
            return;
        }
    };

    logger.log("INFO", &format!("Servidor IPC ativo em {pipe_name}"));

    // Mantém uma instância persistente aberta para não abrir janela de ERROR_FILE_NOT_FOUND entre requisições.
    let mut handle = create_pipe_instance(&pipe_wide, &sd, true);

    while !stop_flag.load(Ordering::Relaxed) {
        if handle.is_invalid() {
            logger.log("ERROR", "Falha em CreateNamedPipeW");
            std::thread::sleep(std::time::Duration::from_millis(250));
            handle = create_pipe_instance(&pipe_wide, &sd, false);
            continue;
        }

        // SAFETY: `handle` é válido e permanece aberto até a saída do loop (ou erro fatal).
        let connected = unsafe {
            match ConnectNamedPipe(handle, None) {
                Ok(()) => true,
                Err(e) => e.code() == ERROR_PIPE_CONNECTED.to_hresult(),
            }
        };

        if connected && !stop_flag.load(Ordering::Relaxed) {
            handle_client(handle, &state, &logger, &on_shutdown);
            // SAFETY: desconecta o cliente sem destruir o pipe, evitando corrida entre poll e clique.
            unsafe {
                let _ = DisconnectNamedPipe(handle);
            }
        } else if !connected {
            // SAFETY: erro fatal em ConnectNamedPipe; recria a instância na próxima iteração.
            unsafe {
                let _ = CloseHandle(handle);
            }
            handle = create_pipe_instance(&pipe_wide, &sd, false);
        }
    }

    if !handle.is_invalid() {
        // SAFETY: fecha o handle persistente ao encerrar o servidor IPC.
        unsafe {
            let _ = CloseHandle(handle);
        }
    }
}

const MAX_IPC_REQUEST_BYTES: usize = 1024 * 1024; // 1 MiB

fn handle_client(
    handle: HANDLE,
    state: &Arc<EngineState>,
    logger: &Arc<RollingLogger>,
    on_shutdown: &Arc<dyn Fn() + Send + Sync>,
) {
    let mut acc = Vec::with_capacity(4096);
    let mut read_buf = [0u8; 4096];

    loop {
        let mut bytes_read: u32 = 0;
        // SAFETY: `handle` está conectado e `read_buf` é válido durante toda a chamada.
        let ok =
            unsafe { ReadFile(handle, Some(&mut read_buf), Some(&mut bytes_read), None) }.is_ok();
        if !ok || bytes_read == 0 {
            break;
        }
        let chunk = &read_buf[..bytes_read as usize];
        if let Some(pos) = chunk.iter().position(|&b| b == b'\n') {
            acc.extend_from_slice(&chunk[..pos]);
            break;
        }
        acc.extend_from_slice(chunk);
        if acc.len() >= MAX_IPC_REQUEST_BYTES {
            write_response(
                handle,
                &IpcResponse::Error {
                    message: "Requisição IPC excedeu o limite máximo de 1 MiB".to_string(),
                },
            );
            return;
        }
    }

    if acc.is_empty() {
        return;
    }

    let line = match std::str::from_utf8(&acc) {
        Ok(s) => s.trim(),
        Err(_) => {
            write_response(
                handle,
                &IpcResponse::Error {
                    message: "Requisição IPC não é UTF-8 válido".to_string(),
                },
            );
            return;
        }
    };

    let req: IpcRequest = match serde_json::from_str(line) {
        Ok(r) => r,
        Err(e) => {
            write_response(
                handle,
                &IpcResponse::Error {
                    message: format!("JSON inválido: {e}"),
                },
            );
            return;
        }
    };

    let should_exit = matches!(req, IpcRequest::Shutdown);
    let resp = state.handle_request(req, logger);
    write_response(handle, &resp);

    if should_exit {
        on_shutdown();
    }
}

fn write_response(handle: HANDLE, resp: &IpcResponse) {
    if let Ok(mut raw) = serde_json::to_vec(resp) {
        raw.push(b'\n');
        let mut written: u32 = 0;
        // SAFETY: `handle` é um pipe conectado e `raw` vive até o fim da chamada.
        // FlushFileBuffers garante que o cliente termine de ler antes de DisconnectNamedPipe.
        unsafe {
            let _ = WriteFile(handle, Some(&raw), Some(&mut written), None);
            let _ = FlushFileBuffers(handle);
        }
    }
}

/// Helper simples para clientes enviarem uma requisição única (reaproveitado em testes).
#[allow(dead_code)]
pub fn send_once_blocking(req: &IpcRequest) -> Result<IpcResponse, String> {
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(PIPE_NAME)
        .map_err(|e| format!("Não foi possível conectar ao rgb-ctrldeck-engine: {e}"))?;
    let mut line = serde_json::to_string(req).map_err(|e| e.to_string())?;
    line.push('\n');
    file.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    file.flush().map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(file);
    let mut resp_line = String::new();
    reader
        .read_line(&mut resp_line)
        .map_err(|e| e.to_string())?;
    serde_json::from_str(resp_line.trim()).map_err(|e| e.to_string())
}

// Mantém referência limpa à trait sem aviso quando não usada em build específico.
#[allow(dead_code)]
fn _unused_raw_handle_marker(_: std::fs::File) {
    let _ = <std::fs::File as FromRawHandle>::from_raw_handle;
}

#[cfg(test)]
mod tests {
    use super::*;
    use rgb_ctrldeck_core::EngineConfig;

    #[test]
    fn persistent_pipe_handles_30_rapid_requests() {
        let pipe_name = format!(r"\\.\pipe\rgb-ctrldeck-ipc-test-{}", std::process::id());
        let state = Arc::new(EngineState::new(true, EngineConfig::default()));
        let logger = Arc::new(RollingLogger::new(
            std::env::temp_dir().join(format!("rgb-ctrldeck-pipe-test-{}.log", std::process::id())),
        ));
        let stop = Arc::new(AtomicBool::new(false));
        let stop_cb = Arc::clone(&stop);
        let on_shutdown: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            stop_cb.store(true, Ordering::Relaxed);
        });

        let server_pipe = pipe_name.clone();
        let server_stop = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            run_pipe_server_on(&server_pipe, state, logger, server_stop, on_shutdown);
        });

        // Aguarda o servidor criar o pipe.
        std::thread::sleep(std::time::Duration::from_millis(80));

        for i in 0..30 {
            let mut file_opt = None;
            let mut last_err = None;
            for attempt in 0..10 {
                match std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&pipe_name)
                {
                    Ok(f) => {
                        file_opt = Some(f);
                        break;
                    }
                    Err(e) if e.raw_os_error() == Some(231) && attempt < 9 => {
                        last_err = Some(e);
                        std::thread::sleep(std::time::Duration::from_millis(2));
                    }
                    Err(e) => {
                        last_err = Some(e);
                        break;
                    }
                }
            }
            let mut file = file_opt
                .unwrap_or_else(|| panic!("Falha ao abrir pipe na requisição {i}: {:?}", last_err));
            let mut line = serde_json::to_string(&IpcRequest::Ping).unwrap();
            line.push('\n');
            file.write_all(line.as_bytes()).unwrap();
            file.flush().unwrap();
            let mut reader = BufReader::new(file);
            let mut resp_line = String::new();
            reader.read_line(&mut resp_line).unwrap();
            let resp: IpcResponse = serde_json::from_str(resp_line.trim()).unwrap();
            assert!(matches!(resp, IpcResponse::Ok { .. }));
        }

        // Encerra o servidor via Shutdown.
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&pipe_name)
        {
            let mut line = serde_json::to_string(&IpcRequest::Shutdown).unwrap();
            line.push('\n');
            let _ = file.write_all(line.as_bytes());
            let _ = file.flush();
        }
        let _ = handle.join();
    }
}
