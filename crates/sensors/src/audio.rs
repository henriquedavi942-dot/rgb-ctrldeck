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

const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;
// GUID {00000003-0000-0010-8000-00aa00389b71} em representação Windows little-endian.
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT_BYTES: [u8; 16] = [
    0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];

/// Confirma se o formato de mixagem WASAPI entrega amostras `f32` IEEE float de 32 bits.
fn is_ieee_float_format(format_tag: u16, bits: u16, subformat: Option<[u8; 16]>) -> bool {
    if bits != 32 {
        return false;
    }
    match format_tag {
        WAVE_FORMAT_IEEE_FLOAT => true,
        WAVE_FORMAT_EXTENSIBLE => subformat == Some(KSDATAFORMAT_SUBTYPE_IEEE_FLOAT_BYTES),
        _ => false,
    }
}

/// Converte uma janela de `FFT_SIZE` amostras PCM mono em 16 bandas logarítmicas (`0.0..=1.0`).
pub fn compute_spectrum_bands(samples: &[f32; FFT_SIZE]) -> [f32; BAND_COUNT] {
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(FFT_SIZE);

    let mut buffer: Vec<Complex<f32>> = samples
        .iter()
        .enumerate()
        .map(|(i, &s)| {
            // Sanitiza amostras não-finitas antes de aplicar a janela.
            let sample = if s.is_finite() { s } else { 0.0 };
            // Janela de Hann para reduzir vazamento espectral.
            let w = 0.5 * (1.0 - (std::f32::consts::TAU * i as f32 / (FFT_SIZE - 1) as f32).cos());
            Complex {
                re: sample * w,
                im: 0.0,
            }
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

/// Converte frames PCM intercalados em mono e acumula em um ring buffer circular.
pub fn mix_f32_frames_to_mono(
    slice: &[f32],
    channels: usize,
    ring: &mut [f32; FFT_SIZE],
    ring_pos: &mut usize,
) {
    if channels == 0 {
        return;
    }
    for frame in slice.chunks_exact(channels) {
        let mut mono = 0.0_f32;
        for &s in frame {
            mono += if s.is_finite() { s } else { 0.0 };
        }
        ring[*ring_pos % FFT_SIZE] = mono / channels as f32;
        *ring_pos = (*ring_pos + 1) % FFT_SIZE;
    }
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
            .name("rgb-ctrldeck-audio-fft".to_string())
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
        let format_tag = (*pwfx).wFormatTag;
        let subformat = if format_tag == WAVE_FORMAT_EXTENSIBLE && (*pwfx).cbSize >= 22 {
            // SAFETY: WAVEFORMATEXTENSIBLE garante 40 bytes totais (SubFormat em 24..40) quando cbSize >= 22.
            let raw = std::slice::from_raw_parts(pwfx.cast::<u8>(), 40);
            let mut guid = [0u8; 16];
            guid.copy_from_slice(&raw[24..40]);
            Some(guid)
        } else {
            None
        };
        let is_float_32 = is_ieee_float_format(format_tag, bits, subformat);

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
                if !data_ptr.is_null() && num_frames > 0 && is_float_32 {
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
                        mix_f32_frames_to_mono(slice, channels, &mut ring, &mut ring_pos);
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

    #[test]
    fn compute_spectrum_bands_sanitizes_non_finite() {
        let mut samples = [0.0_f32; FFT_SIZE];
        for (i, s) in samples.iter_mut().enumerate() {
            *s = (std::f32::consts::TAU * 8.0 * i as f32 / FFT_SIZE as f32).sin();
        }
        samples[0] = f32::NAN;
        samples[7] = f32::INFINITY;
        samples[13] = f32::NEG_INFINITY;
        let bands = compute_spectrum_bands(&samples);
        for (b, v) in bands.iter().enumerate() {
            assert!(v.is_finite(), "banda {b} não finita: {v}");
            assert!((0.0..=1.0).contains(v), "banda {b} fora de 0.0..=1.0: {v}");
        }
    }

    #[test]
    fn mix_f32_frames_to_mono_zero_channels_is_noop() {
        let mut ring = [0.0_f32; FFT_SIZE];
        let mut ring_pos = 5usize;
        mix_f32_frames_to_mono(&[0.1, 0.2, 0.3, 0.4], 0, &mut ring, &mut ring_pos);
        assert_eq!(ring_pos, 5);
        assert!(ring.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn mix_f32_frames_to_mono_stereo_and_mono() {
        let mut ring = [0.0_f32; FFT_SIZE];
        let mut ring_pos = 0usize;
        mix_f32_frames_to_mono(&[0.2, 0.8, f32::NAN, 0.4], 2, &mut ring, &mut ring_pos);
        assert_eq!(ring_pos, 2);
        assert!((ring[0] - 0.5).abs() < 1e-6, "frame estéreo 1: {}", ring[0]);
        assert!((ring[1] - 0.2).abs() < 1e-6, "frame estéreo 2: {}", ring[1]);

        mix_f32_frames_to_mono(&[0.5, -0.25, f32::INFINITY], 1, &mut ring, &mut ring_pos);
        assert_eq!(ring_pos, 5);
        assert!((ring[2] - 0.5).abs() < 1e-6, "mono 1: {}", ring[2]);
        assert!((ring[3] + 0.25).abs() < 1e-6, "mono 2: {}", ring[3]);
        assert_eq!(ring[4], 0.0, "mono não-finito deve virar 0.0");
    }

    #[test]
    fn mix_f32_frames_to_mono_wraps_around() {
        let mut ring = [0.0_f32; FFT_SIZE];
        let mut ring_pos = FFT_SIZE - 1;
        mix_f32_frames_to_mono(&[0.25, 0.75, 1.0, 1.0], 2, &mut ring, &mut ring_pos);
        assert_eq!(ring_pos, 1);
        assert!((ring[FFT_SIZE - 1] - 0.5).abs() < 1e-6);
        assert!((ring[0] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn is_ieee_float_format_validates_pcm_and_extensible() {
        assert!(!is_ieee_float_format(1, 16, None));
        assert!(!is_ieee_float_format(1, 32, None));
        assert!(is_ieee_float_format(WAVE_FORMAT_IEEE_FLOAT, 32, None));
        assert!(!is_ieee_float_format(WAVE_FORMAT_IEEE_FLOAT, 16, None));
        assert!(is_ieee_float_format(
            WAVE_FORMAT_EXTENSIBLE,
            32,
            Some(KSDATAFORMAT_SUBTYPE_IEEE_FLOAT_BYTES)
        ));
        let pcm_guid = [
            0x01, 0x00, 0x00, 0x00, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71,
        ];
        assert!(!is_ieee_float_format(
            WAVE_FORMAT_EXTENSIBLE,
            32,
            Some(pcm_guid)
        ));
        assert!(!is_ieee_float_format(WAVE_FORMAT_EXTENSIBLE, 32, None));
    }
}
