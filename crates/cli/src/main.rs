use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::time::Instant;

use rgb95_core::{
    EffectKind, IpcRequest, IpcResponse, LcdMode, LcdRotation, LcdSceneConfig, PIPE_NAME, Rgb,
};
use rgb95_devices::jungle_leopard_lcd::{
    DEFAULT_HEIGHT, DEFAULT_MAX_JPEG_KB, DEFAULT_WIDTH, encode_rgb_to_jpeg,
    generate_test_pattern_rgb,
};

fn send_request(req: &IpcRequest) -> Result<IpcResponse, String> {
    let mut last_err = None;
    let mut pipe_opt = None;
    for attempt in 0..12 {
        match OpenOptions::new().read(true).write(true).open(PIPE_NAME) {
            Ok(f) => {
                pipe_opt = Some(f);
                break;
            }
            Err(e) => {
                let transient = matches!(e.raw_os_error(), Some(2) | Some(231));
                last_err = Some(e);
                if !transient || attempt == 11 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
        }
    }
    let mut pipe = pipe_opt.ok_or_else(|| {
        let e = last_err
            .map(|x| x.to_string())
            .unwrap_or_else(|| "pipe indisponível".to_string());
        format!(
            "Não foi possível conectar ao rgb95-engine ({PIPE_NAME}): {e}. \
             Inicie o rgb95-engine.exe primeiro."
        )
    })?;

    let mut payload = serde_json::to_string(req).map_err(|e| e.to_string())?;
    payload.push('\n');
    pipe.write_all(payload.as_bytes())
        .map_err(|e| format!("Falha ao enviar comando: {e}"))?;
    pipe.flush()
        .map_err(|e| format!("Falha ao enviar comando: {e}"))?;

    let mut reader = BufReader::new(pipe);
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|e| format!("Falha ao ler resposta do motor: {e}"))?;
    serde_json::from_str(line.trim()).map_err(|e| format!("Resposta inválida: {e}"))
}

fn run_bench_jpeg(iterations: usize) -> Result<(), String> {
    let pattern = generate_test_pattern_rgb(DEFAULT_WIDTH, DEFAULT_HEIGHT);
    let mut total_bytes = 0usize;
    let mut last_quality = 0u8;

    let start = Instant::now();
    for _ in 0..iterations {
        let (jpeg, q) = encode_rgb_to_jpeg(
            &pattern,
            DEFAULT_WIDTH,
            DEFAULT_HEIGHT,
            92,
            DEFAULT_MAX_JPEG_KB,
        )?;
        total_bytes += jpeg.len();
        last_quality = q;
    }
    let elapsed = start.elapsed();
    let avg_ms = elapsed.as_secs_f64() * 1000.0 / iterations as f64;
    let avg_kb = (total_bytes as f64 / iterations as f64) / 1024.0;

    println!(
        "bench-jpeg (jpeg-encoder, {DEFAULT_WIDTH}x{DEFAULT_HEIGHT}, {iterations} iterações): \
         média = {avg_ms:.2} ms/frame, tamanho médio = {avg_kb:.1} KB, qualidade = {last_quality}"
    );
    Ok(())
}

fn print_usage() {
    println!(
        "Uso: rgb95-cli <comando>\n\
         Comandos:\n\
         \tstatus\n\
         \tcolor <#RRGGBB>\n\
         \tchannel <1..8> <#RRGGBB>\n\
         \teffect <solid|breathing|cycle|rainbow|wave|comet|twinkle|strimer> [velocidade|branco|laranja]\n\
         \tbrightness <0..100>\n\
         \tfps <10..60>\n\
         \ton\n\
         \toff\n\
         \tlcd-test\n\
         \tlcd-dashboard\n\
         \tlcd-rotate <0|90|180|270>\n\
         \tlcd-gif <caminho>\n\
         \tlcd-mjpeg <caminho>\n\
         \tlcd-image <caminho>\n\
         \tlcd-brightness <0..100>\n\
         \timport-signalrgb\n\
         \tscan-devices [--all]\n\
         \tbench-jpeg [iterações]\n\
         \tshutdown"
    );
}

/// Classifica argumentos meta (versão/ajuda). Retorna `None` para comandos comuns.
fn classify_meta_arg(arg: &str) -> Option<&'static str> {
    match arg {
        "--version" | "-V" | "version" => Some("version"),
        "--help" | "-h" | "help" => Some("help"),
        _ => None,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        print_usage();
        return;
    }

    match classify_meta_arg(&args[0]) {
        Some("version") => {
            println!("RGB CtrlDeck v{}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some("help") => {
            print_usage();
            return;
        }
        _ => {}
    }

    let result: Result<Option<IpcRequest>, String> = match args[0].as_str() {
        "status" => Ok(Some(IpcRequest::Status)),
        "on" => Ok(Some(IpcRequest::SetLightsOn)),
        "off" => Ok(Some(IpcRequest::SetLightsOff)),
        "lcd-test" => Ok(Some(IpcRequest::SetLcdTestPattern)),
        "import-signalrgb" => Ok(Some(IpcRequest::ImportSignalRgb)),
        "shutdown" => Ok(Some(IpcRequest::Shutdown)),
        "color" => args
            .get(1)
            .ok_or_else(|| "Informe a cor hex (#RRGGBB)".to_string())
            .and_then(|h| Rgb::from_hex(h))
            .map(|color| Some(IpcRequest::SetSolid { color })),
        "channel" => (|| {
            let ch: u8 = args
                .get(1)
                .ok_or_else(|| "Informe o canal (1..8)".to_string())?
                .parse()
                .map_err(|_| "Canal deve ser um número de 1 a 8".to_string())?;
            let color = Rgb::from_hex(
                args.get(2)
                    .ok_or_else(|| "Informe a cor hex (#RRGGBB)".to_string())?,
            )?;
            Ok(Some(IpcRequest::SetChannelTest { channel: ch, color }))
        })(),
        "brightness" => args
            .get(1)
            .ok_or_else(|| "Informe o brilho (0..100)".to_string())
            .and_then(|v| v.parse::<u8>().map_err(|_| "Brilho inválido".to_string()))
            .map(|value| Some(IpcRequest::SetBrightness { value })),
        "fps" => args
            .get(1)
            .ok_or_else(|| "Informe o FPS (10..60)".to_string())
            .and_then(|v| v.parse::<u32>().map_err(|_| "FPS inválido".to_string()))
            .and_then(|fps| {
                if (10..=60).contains(&fps) {
                    Ok(Some(IpcRequest::SetFps { fps }))
                } else {
                    Err("FPS deve estar entre 10 e 60.".to_string())
                }
            }),
        "lcd-dashboard" => {
            let mut scene = LcdSceneConfig::load_or_default(&LcdSceneConfig::default_path());
            scene.mode = LcdMode::Dashboard;
            Ok(Some(IpcRequest::SetLcdScene {
                scene: Box::new(scene),
            }))
        }
        "lcd-rotate" => args
            .get(1)
            .ok_or_else(|| "Informe a rotação (0, 90, 180 ou 270)".to_string())
            .and_then(|v| v.parse::<u16>().map_err(|_| "Rotação inválida".to_string()))
            .and_then(LcdRotation::from_degrees)
            .map(|rotation| {
                let mut scene = LcdSceneConfig::load_or_default(&LcdSceneConfig::default_path());
                scene.rotation = rotation;
                Some(IpcRequest::SetLcdScene {
                    scene: Box::new(scene),
                })
            }),
        "lcd-gif" => args
            .get(1)
            .ok_or_else(|| "Informe o caminho do arquivo .gif".to_string())
            .map(|p| {
                let mut scene = LcdSceneConfig::load_or_default(&LcdSceneConfig::default_path());
                scene.mode = LcdMode::AnimatedGif { path: p.clone() };
                Some(IpcRequest::SetLcdScene {
                    scene: Box::new(scene),
                })
            }),
        "lcd-mjpeg" => args
            .get(1)
            .ok_or_else(|| "Informe o caminho do arquivo .mjpeg".to_string())
            .map(|p| {
                let mut scene = LcdSceneConfig::load_or_default(&LcdSceneConfig::default_path());
                scene.mode = LcdMode::MjpegVideo { path: p.clone() };
                Some(IpcRequest::SetLcdScene {
                    scene: Box::new(scene),
                })
            }),
        "lcd-brightness" => args
            .get(1)
            .ok_or_else(|| "Informe o brilho do LCD (0..100)".to_string())
            .and_then(|v| v.parse::<u8>().map_err(|_| "Brilho inválido".to_string()))
            .map(|value| Some(IpcRequest::SetLcdBrightness { value })),
        "lcd-image" => args
            .get(1)
            .ok_or_else(|| "Informe o caminho da imagem".to_string())
            .map(|p| Some(IpcRequest::SetLcdImage { path: p.clone() })),
        "effect" => (|| {
            let name = args
                .get(1)
                .ok_or_else(|| "Informe o efeito".to_string())?
                .as_str();
            let speed: f32 = args.get(2).map(|s| s.parse().unwrap_or(1.0)).unwrap_or(1.0);
            let effect = match name {
                "solid" => EffectKind::Solid {
                    color: Rgb::new(0xFF, 0xD4, 0x00),
                },
                "breathing" => EffectKind::Breathing {
                    color: Rgb::new(0xFF, 0x3E, 0xA5),
                    speed,
                },
                "cycle" => EffectKind::Cycle { speed },
                "rainbow" => EffectKind::Rainbow { speed },
                "wave" => EffectKind::Wave {
                    color_a: Rgb::new(0x00, 0x00, 0x80),
                    color_b: Rgb::new(0xFF, 0xD4, 0x00),
                    speed,
                },
                "comet" => EffectKind::Comet {
                    color: Rgb::WHITE,
                    speed,
                },
                "twinkle" => EffectKind::Twinkle {
                    color: Rgb::new(0xFF, 0xD4, 0x00),
                    speed,
                },
                "strimer" => {
                    let preset = args.get(2).cloned();
                    return Ok(Some(IpcRequest::SetStrimer { preset }));
                }
                other => return Err(format!("Efeito desconhecido: {other}")),
            };
            Ok(Some(IpcRequest::SetEffect { effect }))
        })(),
        "bench-jpeg" => {
            let iters = args
                .get(1)
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(100);
            match run_bench_jpeg(iters) {
                Ok(()) => Ok(None),
                Err(e) => Err(e),
            }
        }
        "scan-devices" => {
            let include_all = args.get(1).is_some_and(|a| a == "--all");
            let found = rgb95_devices::scanner::scan_all_devices(include_all);
            println!(
                "{}",
                serde_json::to_string_pretty(&found).unwrap_or_default()
            );
            Ok(None)
        }
        other => {
            print_usage();
            Err(format!("Comando desconhecido: {other}"))
        }
    };

    match result {
        Ok(None) => {}
        Ok(Some(req)) => match send_request(&req) {
            Ok(IpcResponse::Ok { message }) => println!("OK: {message}"),
            Ok(IpcResponse::Status(s)) => {
                println!("{}", serde_json::to_string_pretty(&s).unwrap_or_default());
            }
            Ok(IpcResponse::Preview(p)) => {
                println!("{}", serde_json::to_string_pretty(&p).unwrap_or_default());
            }
            Ok(IpcResponse::Profiles(list)) => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&list).unwrap_or_default()
                );
            }
            Ok(IpcResponse::LcdScene(scene)) => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&scene).unwrap_or_default()
                );
            }
            Ok(IpcResponse::Error { message }) => {
                eprintln!("ERRO: {message}");
                std::process::exit(1);
            }
            Ok(rgb95_core::IpcResponse::LcdPreview {
                jpeg_bytes,
                width,
                height,
            }) => {
                println!(
                    "OK: Preview LCD {width}x{height} ({} bytes JPEG)",
                    jpeg_bytes.len()
                );
            }
            Err(e) => {
                eprintln!("ERRO: {e}");
                std::process::exit(1);
            }
        },
        Err(e) => {
            eprintln!("ERRO: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::classify_meta_arg;

    #[test]
    fn version_aliases() {
        assert_eq!(classify_meta_arg("--version"), Some("version"));
        assert_eq!(classify_meta_arg("-V"), Some("version"));
        assert_eq!(classify_meta_arg("version"), Some("version"));
    }

    #[test]
    fn help_aliases() {
        assert_eq!(classify_meta_arg("--help"), Some("help"));
        assert_eq!(classify_meta_arg("-h"), Some("help"));
        assert_eq!(classify_meta_arg("help"), Some("help"));
    }

    #[test]
    fn regular_commands_are_not_meta() {
        assert_eq!(classify_meta_arg("status"), None);
        assert_eq!(classify_meta_arg("color"), None);
        assert_eq!(classify_meta_arg(""), None);
        assert_eq!(classify_meta_arg("-version"), None);
    }
}
