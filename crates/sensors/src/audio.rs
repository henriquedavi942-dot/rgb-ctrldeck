//! Captura de áudio do sistema via WASAPI Loopback + FFT de 512 pontos (`rustfft`).
//! Só inicia a thread quando o visualizador de áudio está ativo; zero custo quando desligado.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, IAudioCaptureClient, IAudioClient,
    IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};

pub const FFT_SIZE: usize = 512;
pub const BAND_COUNT: usize = 16;

/// Converte uma janela de `FFT_SIZE` amostras PCM mono em 16 bandas logarítmicas (`0.0..=1.0`).
pub fn compute_spectrum_bands(samples: &[f32; FFT_SIZE]) -> [f32; BAND_COUNT] {
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(FFT_SIZE);

    let mut buffer: Vec<Complex<f32>> = samples
        .iter()
        .enumerate()
        .map(|(i, &s)| {
            // Janela de Hann para reduzir vazamento espectral.
            let w = 0.5 * (1.0 - (std::f32::consts::TAU * i as f32 / (FFT_SIZE - 1) as f32).cos());
            Complex { re: s * w, im: 0.0 }
        })
        .collect();

    fft.process(&mut buffer);

    let half = FFT_SIZE / 2;
    let mut bands = [0.0_f32; BAND_COUNT];
    // Faixas logarítmicas de bin 1 até `half`.
    for (b, slot) in bands.iter_mut().enumerate() {
        let f0 = (b as f32 / BAND_COUNT as f32).powi(2);
        let f1 = ((b + 1) as f32 / BAND_COUNT as f32).powi(2);
        let i0 = ((f0 * half as f32) as usize).max(1).min(half - 1);
        let i1 = ((f1 * half as f32) as usize).max(i0 + 1).min(half);
        let mut sum = 0.0_f32;
        for bin in &buffer[i0..i1] {
            sum += bin.norm();
        }
        let avg = sum / ((i1 - i0) as f32);
        *slot = (avg / 24.0).clamp(0.0, 1.0);
    }
    bands
}

pub struct AudioLoopbackWorker {
    bands: Arc<Mutex<[f32; BAND_COUNT]>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl AudioLoopbackWorker {
    pub fn start() -> Self {
        let bands = Arc::new(Mutex::new([0.0_f32; BAND_COUNT]));
        let stop = Arc::new(AtomicBool::new(false));
        let b_clone = Arc::clone(&bands);
        let s_clone = Arc::clone(&stop);

        let handle = std::thread::Builder::new()
            .name("rgb95-audio-fft".to_string())
            .spawn(move || run_wasapi_loop(b_clone, s_clone))
            .ok();

        Self {
            bands,
            stop,
            handle,
        }
    }

    pub fn latest_bands(&self) -> [f32; BAND_COUNT] {
        self.bands.lock().map(|g| *g).unwrap_or([0.0; BAND_COUNT])
    }
}

impl Drop for AudioLoopbackWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn run_wasapi_loop(bands: Arc<Mutex<[f32; BAND_COUNT]>>, stop: Arc<AtomicBool>) {
    // SAFETY: inicializa COM MTA nesta thread e faz cleanup ao final.
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let should_uninit = hr.is_ok();
        let _ = run_wasapi_inner(&bands, &stop);
        if should_uninit {
            CoUninitialize();
        }
    }
}

unsafe fn run_wasapi_inner(
    bands: &Arc<Mutex<[f32; BAND_COUNT]>>,
    stop: &Arc<AtomicBool>,
) -> windows::core::Result<()> {
    // SAFETY: todas as interfaces COM são usadas apenas nesta thread MTA.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let pwfx: *mut WAVEFORMATEX = client.GetMixFormat()?;
        if pwfx.is_null() {
            return Ok(());
        }
        let channels = (*pwfx).nChannels.max(1) as usize;
        let bits = (*pwfx).wBitsPerSample;

        // Buffer de 100 ms em modo compartilhado loopback.
        let init_res = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            1_000_000,
            0,
            pwfx,
            None,
        );
        CoTaskMemFree(Some(pwfx.cast()));
        init_res?;

        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;

        let mut ring = [0.0_f32; FFT_SIZE];
        let mut ring_pos = 0usize;
        let mut smooth = [0.0_f32; BAND_COUNT];

        while !stop.load(Ordering::Relaxed) {
            let mut packet_len = capture.GetNextPacketSize().unwrap_or(0);
            let mut got_audio = false;

            while packet_len > 0 {
                let mut data_ptr: *mut u8 = std::ptr::null_mut();
                let mut num_frames = 0u32;
                let mut flags = 0u32;
                if capture
                    .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                    .is_err()
                {
                    break;
                }
                if !data_ptr.is_null() && num_frames > 0 && bits == 32 {
                    if (flags & 2) != 0 {
                        // AUDCLNT_BUFFERFLAGS_SILENT: preenche com silêncio em vez de ler lixo.
                        for _ in 0..num_frames {
                            ring[ring_pos] = 0.0;
                            ring_pos = (ring_pos + 1) % FFT_SIZE;
                        }
                    } else {
                        let total_samples = num_frames as usize * channels;
                        let slice =
                            std::slice::from_raw_parts(data_ptr as *const f32, total_samples);
                        for frame in slice.chunks_exact(channels) {
                            let mut mono = 0.0_f32;
                            for &s in frame {
                                mono += s;
                            }
                            ring[ring_pos] = mono / channels as f32;
                            ring_pos = (ring_pos + 1) % FFT_SIZE;
                        }
                        got_audio = true;
                    }
                }
                let _ = capture.ReleaseBuffer(num_frames);
                packet_len = capture.GetNextPacketSize().unwrap_or(0);
            }

            if got_audio {
                let mut ordered = [0.0_f32; FFT_SIZE];
                for (i, slot) in ordered.iter_mut().enumerate() {
                    *slot = ring[(ring_pos + i) % FFT_SIZE];
                }
                let raw = compute_spectrum_bands(&ordered);
                for i in 0..BAND_COUNT {
                    smooth[i] = raw[i].max(smooth[i] * 0.78);
                }
                if let Ok(mut g) = bands.lock() {
                    *g = smooth;
                }
            } else {
                // Decaimento suave quando em silêncio.
                for s in &mut smooth {
                    *s *= 0.85;
                }
                if let Ok(mut g) = bands.lock() {
                    *g = smooth;
                }
            }

            std::thread::sleep(Duration::from_millis(20));
        }

        let _ = client.Stop();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_bands_detects_sine_wave() {
        let mut samples = [0.0_f32; FFT_SIZE];
        for (i, s) in samples.iter_mut().enumerate() {
            *s = (std::f32::consts::TAU * 8.0 * i as f32 / FFT_SIZE as f32).sin();
        }
        let bands = compute_spectrum_bands(&samples);
        let max_val = bands.iter().copied().fold(0.0_f32, f32::max);
        assert!(
            max_val > 0.2,
            "Esperava energia espectral > 0.2, obtido {max_val}"
        );
    }
}
