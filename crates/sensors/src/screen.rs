//! Captura leve de monitor via Win32 GDI `StretchBlt` para `32×18` (~2,3 KB/quadro)
//! com suavização temporal EMA para o efeito Ambiente de Tela (Ambilight).

use std::ffi::c_void;

use rgb_ctrldeck_core::Rgb;
use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, EnumDisplayMonitors, GdiFlush, GetDC, HALFTONE, HDC, HGDIOBJ, HMONITOR,
    ReleaseDC, SRCCOPY, SelectObject, SetStretchBltMode, StretchBlt,
};

pub const GRID_W: usize = 32;
pub const GRID_H: usize = 18;

#[derive(Debug, Clone, Copy)]
struct MonitorRect {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

unsafe extern "system" fn enum_mon_proc(
    _mon: HMONITOR,
    _hdc: HDC,
    rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    if !rect.is_null() && lparam.0 != 0 {
        // SAFETY: `lparam` aponta para `Vec<MonitorRect>` vivo durante EnumDisplayMonitors.
        unsafe {
            let list = &mut *(lparam.0 as *mut Vec<MonitorRect>);
            let r = *rect;
            list.push(MonitorRect {
                left: r.left,
                top: r.top,
                width: (r.right - r.left).max(1),
                height: (r.bottom - r.top).max(1),
            });
        }
    }
    BOOL(1)
}

fn list_monitors() -> Vec<MonitorRect> {
    let mut mons = Vec::new();
    // SAFETY: callback síncrono apenas lê `RECT` e faz push no `Vec` local.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_mon_proc),
            LPARAM(&mut mons as *mut Vec<MonitorRect> as isize),
        );
    }
    if mons.is_empty() {
        mons.push(MonitorRect {
            left: 0,
            top: 0,
            width: 2560,
            height: 1440,
        });
    }
    mons
}

pub struct ScreenCapturer {
    screen_dc: HDC,
    mem_dc: HDC,
    dib: HGDIOBJ,
    old_obj: HGDIOBJ,
    pixels_ptr: *const u8,
    monitors: Vec<MonitorRect>,
    smooth: Vec<[f32; 3]>,
}

// SAFETY: handles GDI e ponteiro DIB pertencem exclusivamente à thread do worker RGB.
unsafe impl Send for ScreenCapturer {}

impl ScreenCapturer {
    pub fn new() -> Option<Self> {
        // SAFETY: cria DC de tela + DC de memória + DIBSection 32×18 32-bit BGRA.
        unsafe {
            let screen_dc = GetDC(None);
            if screen_dc.is_invalid() {
                return None;
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_invalid() {
                let _ = ReleaseDC(None, screen_dc);
                return None;
            }
            let _ = SetStretchBltMode(mem_dc, HALFTONE);

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: GRID_W as i32,
                    biHeight: -(GRID_H as i32), // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(bmp) = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(mem_dc);
                let _ = ReleaseDC(None, screen_dc);
                return None;
            };
            if bits.is_null() {
                let _ = DeleteObject(HGDIOBJ(bmp.0));
                let _ = DeleteDC(mem_dc);
                let _ = ReleaseDC(None, screen_dc);
                return None;
            }

            let dib = HGDIOBJ(bmp.0);
            let old_obj = SelectObject(mem_dc, dib);

            Some(Self {
                screen_dc,
                mem_dc,
                dib,
                old_obj,
                pixels_ptr: bits as *const u8,
                monitors: list_monitors(),
                smooth: vec![[0.0, 0.0, 0.0]; GRID_W * GRID_H],
            })
        }
    }

    pub fn capture_grid(&mut self, monitor_index: u8, smoothing: f32) -> Vec<Rgb> {
        let mon = self
            .monitors
            .get(usize::from(monitor_index))
            .copied()
            .unwrap_or(self.monitors[0]);

        let raw_rgb = unsafe {
            let _ = StretchBlt(
                self.mem_dc,
                0,
                0,
                GRID_W as i32,
                GRID_H as i32,
                self.screen_dc,
                mon.left,
                mon.top,
                mon.width,
                mon.height,
                SRCCOPY,
            );
            let _ = GdiFlush();
            let bgra = std::slice::from_raw_parts(self.pixels_ptr, GRID_W * GRID_H * 4);
            bgra_to_rgb24(bgra)
        };

        apply_ema(&mut self.smooth, &raw_rgb, smoothing)
    }
}

impl Drop for ScreenCapturer {
    fn drop(&mut self) {
        // SAFETY: restaura objeto antigo e libera bitmap/DCs criados em `new`.
        unsafe {
            let _ = SelectObject(self.mem_dc, self.old_obj);
            let _ = DeleteObject(self.dib);
            let _ = DeleteDC(self.mem_dc);
            let _ = ReleaseDC(None, self.screen_dc);
        }
    }
}

pub fn apply_ema(state: &mut [[f32; 3]], raw: &[Rgb], smoothing: f32) -> Vec<Rgb> {
    let keep = if smoothing.is_finite() {
        smoothing.clamp(0.0, 0.95)
    } else {
        0.0
    };
    let alpha = 1.0 - keep;
    let mut out = Vec::with_capacity(raw.len());
    for (s, c) in state.iter_mut().zip(raw.iter()) {
        s[0] = s[0] * keep + c.r as f32 * alpha;
        s[1] = s[1] * keep + c.g as f32 * alpha;
        s[2] = s[2] * keep + c.b as f32 * alpha;
        out.push(Rgb::new(
            s[0].round().clamp(0.0, 255.0) as u8,
            s[1].round().clamp(0.0, 255.0) as u8,
            s[2].round().clamp(0.0, 255.0) as u8,
        ));
    }
    out
}

/// Converte pixels BGRA (4 bytes: b, g, r, alpha) em `Rgb` (r, g, b).
/// Bytes que não formam um pixel completo são ignorados.
pub fn bgra_to_rgb24(bgra: &[u8]) -> Vec<Rgb> {
    let mut out = Vec::with_capacity(bgra.len() / 4);
    for px in bgra.as_chunks::<4>().0 {
        out.push(Rgb::new(px[2], px[1], px[0]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ema_smoothing_blends_frames() {
        let mut state = vec![[0.0_f32, 0.0, 0.0]; 2];
        let raw = vec![Rgb::new(200, 100, 0), Rgb::new(0, 0, 200)];
        let out = apply_ema(&mut state, &raw, 0.5);
        assert_eq!(out[0], Rgb::new(100, 50, 0));
        assert_eq!(out[1], Rgb::new(0, 0, 100));
    }

    #[test]
    fn ema_nan_smoothing_returns_raw() {
        let mut state = vec![[0.0_f32, 0.0, 0.0]; 2];
        let raw = vec![Rgb::new(11, 22, 33), Rgb::new(44, 55, 66)];
        let out = apply_ema(&mut state, &raw, f32::NAN);
        assert_eq!(out[0], Rgb::new(11, 22, 33));
        assert_eq!(out[1], Rgb::new(44, 55, 66));
    }

    #[test]
    fn ema_smoothing_clamps_to_095() {
        let mut state = vec![[0.0_f32, 0.0, 0.0]; 1];
        let raw = vec![Rgb::new(200, 100, 0)];
        let out = apply_ema(&mut state, &raw, 5.0);
        assert_eq!(out[0], Rgb::new(10, 5, 0));
    }

    #[test]
    fn bgra_to_rgb24_converts_and_ignores_tail() {
        let bgra = [10u8, 20, 30, 255, 40, 50, 60, 255, 99, 88];
        let out = bgra_to_rgb24(&bgra);
        assert_eq!(out, vec![Rgb::new(30, 20, 10), Rgb::new(60, 50, 40)]);
    }

    #[test]
    fn bgra_to_rgb24_empty_or_partial() {
        assert!(bgra_to_rgb24(&[]).is_empty());
        assert!(bgra_to_rgb24(&[1, 2, 3]).is_empty());
    }
}
