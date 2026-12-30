//! Recriação nativa clean-room em Rust do efeito `5-FILEIRAS-STRIMER` (canvas 320×200).
//!
//! Nenhum código HTML/JS do SignalRGB foi copiado; implementação baseada na
//! especificação matemática extraída localmente em fase de análise.

use serde::{Deserialize, Serialize};

use crate::color::Rgb;
use crate::layout::{CANVAS_HEIGHT, CANVAS_WIDTH};

const TOP_H: f32 = 80.0;
const ROW_H: f32 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RowSubEffect {
    Static1,
    Static2,
    Alternate,
    Wave,
    Swirl,
    Pulse,
    Shift,
}

impl RowSubEffect {
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "static1" => Self::Static1,
            "static2" => Self::Static2,
            "alternate" => Self::Alternate,
            "wave" => Self::Wave,
            "swirl" => Self::Swirl,
            "pulse" => Self::Pulse,
            "shift" => Self::Shift,
            _ => Self::Shift,
        }
    }
}

/// Todos os parâmetros das 5 fileiras (F1..F5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FiveRowsStrimerParams {
    // F1 (y = 0..40)
    pub effect_a: Rgb,
    pub effect_b: Rgb,
    pub effect_left_big: RowSubEffect,
    pub effect_speed1: f32,
    // F2 (y = 40..80, espelhada em X)
    pub effect_c: Rgb,
    pub effect_d: Rgb,
    pub effect_right_big: RowSubEffect,
    pub effect_speed2: f32,
    // F3 (y = 80..120, blocos empilhando)
    pub background_color: Rgb,
    pub block_color: Rgb,
    pub falling_speed: f32,
    pub block_size: f32,
    pub seconds_before_clearing: f32,
    pub rainbow_stack: bool,
    pub rainbow_speed: f32,
    pub color_cycle_enabled: bool,
    pub color_cycle_speed: f32,
    // F4 (y = 120..160, barra móvel)
    pub color: Rgb,
    pub random_colors: bool,
    pub speed: f32,
    pub bar_width: f32,
    pub loop_mode: bool,
    pub bg_color: Rgb,
    // F5 (y = 160..200, 8 listras cíclicas)
    pub colors: [Rgb; 8],
    pub bg_color_bottom: Rgb,
    pub bar_thickness: f32,
    pub bar_spacing: f32,
    pub speed_cores: f32,
}

impl Default for FiveRowsStrimerParams {
    fn default() -> Self {
        Self::preset_branco()
    }
}

impl FiveRowsStrimerParams {
    /// Preset `"branco"` importado dos parâmetros ativos do usuário na Fase 0/2.
    pub fn preset_branco() -> Self {
        let cream = Rgb::new(0xFA, 0xE1, 0x8C);
        Self {
            effect_a: cream,
            effect_b: Rgb::BLACK,
            effect_left_big: RowSubEffect::Pulse,
            effect_speed1: 70.0,
            effect_c: Rgb::new(0x5B, 0x00, 0xA4),
            effect_d: Rgb::new(0x14, 0xFF, 0x00),
            effect_right_big: RowSubEffect::Shift,
            effect_speed2: 30.0,
            background_color: Rgb::BLACK,
            block_color: Rgb::new(0x00, 0x04, 0xBE),
            falling_speed: 5.0,
            block_size: 20.0,
            seconds_before_clearing: 2.0,
            rainbow_stack: true,
            rainbow_speed: 40.0,
            color_cycle_enabled: true,
            color_cycle_speed: 10.0,
            color: cream,
            random_colors: false,
            speed: 20.0,
            bar_width: 21.0,
            loop_mode: false,
            bg_color: Rgb::BLACK,
            colors: [cream; 8],
            bg_color_bottom: Rgb::BLACK,
            bar_thickness: 20.0,
            bar_spacing: 75.0,
            speed_cores: 36.0,
        }
    }

    /// Preset `"laranja"` encontrado no registro do SignalRGB.
    pub fn preset_laranja() -> Self {
        let orange = Rgb::new(0xF1, 0x8C, 0x1F);
        let pale_yellow = Rgb::new(0xFA, 0xFA, 0x96);
        let mut p = Self::preset_branco();
        p.effect_a = orange;
        p.color = orange;
        p.colors = [orange; 8];
        p.colors[5] = pale_yellow;
        p
    }
}

/// Estado animado (normalizado a 60 Hz via `dt_secs`).
#[derive(Debug, Clone)]
pub struct FiveRowsStrimerState {
    elapsed_ms: f64,
    // F3: blocos
    blocks_y: Vec<f32>,
    last_block_size: f32,
    counter: i32,
    global_dir_up: bool,
    complete_timer_ms: Option<f64>,
    global_cycle: f32,
    // F4: barra móvel
    bar_x: f32,
    bar_going_right: bool,
    bar_current_color: Rgb,
    rng_state: u32,
    // F5: listras
    offset_listras: f32,
}

impl Default for FiveRowsStrimerState {
    fn default() -> Self {
        Self::new()
    }
}

impl FiveRowsStrimerState {
    pub fn new() -> Self {
        Self {
            elapsed_ms: 0.0,
            blocks_y: Vec::new(),
            last_block_size: 0.0,
            counter: 0,
            global_dir_up: false,
            complete_timer_ms: None,
            global_cycle: 0.0,
            bar_x: 0.0,
            bar_going_right: true,
            bar_current_color: Rgb::new(0xFA, 0xE1, 0x8C),
            rng_state: 0x1234_5678,
            offset_listras: 0.0,
        }
    }

    fn ensure_blocks(&mut self, block_size: f32) {
        let size = block_size.clamp(5.0, 82.0);
        if (self.last_block_size - size).abs() > f32::EPSILON || self.blocks_y.is_empty() {
            let n = (CANVAS_WIDTH / size).ceil() as usize + 1;
            self.blocks_y = vec![-size; n];
            self.last_block_size = size;
            self.counter = 0;
            self.global_dir_up = false;
            self.complete_timer_ms = None;
        }
    }

    fn next_random_color(&mut self) -> Rgb {
        self.rng_state = self
            .rng_state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        let hue = (self.rng_state % 360) as f32;
        Rgb::from_hsv(hue, 1.0, 1.0)
    }

    /// Avança a simulação em `dt_secs` segundos (referência de velocidade = 30 fps do SignalRGB).
    pub fn step(&mut self, dt_secs: f32, params: &FiveRowsStrimerParams) {
        let dt = dt_secs.clamp(0.0, 0.25);
        let dt_scale = dt * 30.0;
        self.elapsed_ms += f64::from(dt) * 1000.0;

        // ── F3: física dos blocos ──
        self.ensure_blocks(params.block_size);
        let size = self.last_block_size;
        let start_y = -size;
        let fall = params.falling_speed.max(0.5) * dt_scale;
        let n = self.blocks_y.len() as i32;

        if params.color_cycle_enabled {
            self.global_cycle = (self.global_cycle + (params.color_cycle_speed / 10.0) * dt_scale)
                .rem_euclid(360.0);
        }

        let idx = self.counter;
        if idx >= 0 && idx < n {
            let yi = self.blocks_y[idx as usize];
            if !self.global_dir_up {
                let target = CANVAS_WIDTH - (idx as f32) * size;
                if yi - start_y < target {
                    self.blocks_y[idx as usize] = (yi + fall).min(target + start_y);
                } else {
                    self.blocks_y[idx as usize] = target + start_y;
                    self.counter += 1;
                }
            } else if yi - start_y > -size {
                self.blocks_y[idx as usize] = yi - fall;
            } else {
                self.counter -= 1;
            }
        } else if self.counter >= n {
            match self.complete_timer_ms {
                None => self.complete_timer_ms = Some(self.elapsed_ms),
                Some(t0)
                    if (self.elapsed_ms - t0)
                        > f64::from(params.seconds_before_clearing.max(0.0)) * 1000.0 =>
                {
                    self.counter = n - 1;
                    self.global_dir_up = !self.global_dir_up;
                    self.complete_timer_ms = None;
                }
                _ => {}
            }
        } else if self.counter <= -1 {
            self.counter = 0;
            self.global_dir_up = !self.global_dir_up;
        }

        // ── F4: barra móvel ──
        let dx_v = (params.speed.max(0.0) / 10.0) * dt_scale;
        let bw = params.bar_width.clamp(1.0, CANVAS_WIDTH);
        if !params.random_colors {
            self.bar_current_color = params.color;
        }
        if params.loop_mode {
            self.bar_x += dx_v;
            if self.bar_x >= CANVAS_WIDTH {
                self.bar_x = -bw;
                if params.random_colors {
                    self.bar_current_color = self.next_random_color();
                }
            }
        } else if self.bar_going_right {
            self.bar_x += dx_v;
            if self.bar_x >= CANVAS_WIDTH - bw {
                self.bar_x = CANVAS_WIDTH - bw;
                self.bar_going_right = false;
                if params.random_colors {
                    self.bar_current_color = self.next_random_color();
                }
            }
        } else {
            self.bar_x -= dx_v;
            if self.bar_x <= 0.0 {
                self.bar_x = 0.0;
                self.bar_going_right = true;
                if params.random_colors {
                    self.bar_current_color = self.next_random_color();
                }
            }
        }

        // ── F5: listras ──
        self.offset_listras += (params.speed_cores / 20.0) * dt_scale;
    }

    /// Avalia a cor em `(x, y)` no canvas `320×200`.
    pub fn eval_pixel(&self, x: f32, y: f32, params: &FiveRowsStrimerParams) -> Rgb {
        let px = x.clamp(0.0, CANVAS_WIDTH - 0.01);
        let py = y.clamp(0.0, CANVAS_HEIGHT - 0.01);

        if py < ROW_H {
            // F1: y ∈ [0, 40)
            self.eval_row_effect(
                params.effect_left_big,
                params.effect_a,
                params.effect_b,
                params.effect_speed1,
                px,
                py,
                0.0,
            )
        } else if py < TOP_H {
            // F2: y ∈ [40, 80), espelhado horizontalmente
            let mirrored_x = CANVAS_WIDTH - px;
            self.eval_row_effect(
                params.effect_right_big,
                params.effect_c,
                params.effect_d,
                params.effect_speed2,
                mirrored_x,
                py,
                ROW_H,
            )
        } else if py < TOP_H + ROW_H {
            // F3: y ∈ [80, 120), blocos caindo/empilhando ao longo de X
            self.eval_f3_blocks(px, params)
        } else if py < TOP_H + ROW_H * 2.0 {
            // F4: y ∈ [120, 160), barra móvel
            let bw = params.bar_width.clamp(1.0, CANVAS_WIDTH);
            if px >= self.bar_x && px < self.bar_x + bw {
                self.bar_current_color
            } else {
                params.bg_color
            }
        } else {
            // F5: y ∈ [160, 200), 8 listras cíclicas
            self.eval_f5_stripes(px, params)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn eval_row_effect(
        &self,
        kind: RowSubEffect,
        color_a: Rgb,
        color_b: Rgb,
        speed: f32,
        x: f32,
        y: f32,
        ypos: f32,
    ) -> Rgb {
        let r_w = CANVAS_WIDTH;
        let r_h = ROW_H;
        let phase = |divisor: f64| -> f32 {
            let v = (self.elapsed_ms * f64::from(speed.max(0.0)) / divisor) % 100_000.0;
            (v / 100_000.0) as f32
        };

        match kind {
            RowSubEffect::Static1 => color_a,
            RowSubEffect::Static2 => color_b,
            RowSubEffect::Alternate => {
                let t = phase(2.0);
                let tau = std::f32::consts::TAU;
                let interpol = if t <= 0.25 {
                    1.0
                } else if t <= 0.5 {
                    ((tau * (t - 0.25) / 0.5).cos()) * 0.5 + 0.5
                } else if t <= 0.75 {
                    0.0
                } else {
                    ((tau * (t - 0.75) / 0.5 + std::f32::consts::PI).cos()) * 0.5 + 0.5
                };
                color_a.lerp(color_b, interpol)
            }
            RowSubEffect::Wave => {
                let t = phase(3.0);
                let start = -2.0 * r_w * (1.0 - t);
                let end = r_w + 2.0 * r_w * t;
                let u = ((x - start) / (end - start).max(1.0)).clamp(0.0, 1.0);
                let thick = 0.5_f32;
                let stops = [
                    (0.0, color_a),
                    (1.0 / 3.0 - thick / 3.0, color_a),
                    (1.0 / 3.0, color_b),
                    (2.0 / 3.0 - thick / 3.0, color_b),
                    (2.0 / 3.0, color_a),
                    (1.0 - thick / 3.0, color_a),
                    (1.0, color_b),
                ];
                sample_stops(&stops, u)
            }
            RowSubEffect::Swirl => {
                let t = phase(3.0);
                let ang = std::f32::consts::TAU * t;
                let cx = r_w * 0.5;
                let cy = ypos + r_h * 0.5;
                let half_diag = (r_w * r_w + r_h * r_h).sqrt() * 0.5 * 0.3;
                let vx = half_diag * ang.cos();
                let vy = half_diag * ang.sin();
                let denom = 4.0 * (vx * vx + vy * vy).max(1e-4);
                let proj = ((x - (cx + vx)) * (-2.0 * vx) + (y - (cy + vy)) * (-2.0 * vy)) / denom;
                color_a.lerp(color_b, proj.clamp(0.0, 1.0))
            }
            RowSubEffect::Pulse => {
                let t = phase(3.0);
                let thick = 0.3_f32;
                let cx = r_w * 0.5;
                let cy = ypos + r_h * 0.5;
                let radius = r_w.max(r_h);
                let d = (((x - cx).powi(2) + (y - cy).powi(2)).sqrt() / radius).clamp(0.0, 1.0);
                let tt = 2.0 * t;
                if tt < 1.0 - thick {
                    let stops = [
                        (0.0, color_a),
                        (tt, color_a),
                        (tt + thick, color_b),
                        (1.0, color_b),
                    ];
                    sample_stops(&stops, d)
                } else if tt < 1.0 {
                    let c0 = color_b.lerp(color_a, 1.0 - tt);
                    let stops = [(0.0, c0), (tt - (1.0 - thick), color_a), (1.0, color_a)];
                    sample_stops(&stops, d)
                } else if tt < 2.0 - thick {
                    let s = tt - 1.0;
                    let stops = [
                        (0.0, color_b),
                        (s, color_b),
                        (s + thick, color_a),
                        (1.0, color_a),
                    ];
                    sample_stops(&stops, d)
                } else {
                    let s = tt - 1.0;
                    let c0 = color_a.lerp(color_b, 2.0 - tt);
                    let stops = [(0.0, c0), (s - (1.0 - thick), color_b), (1.0, color_b)];
                    sample_stops(&stops, d)
                }
            }
            RowSubEffect::Shift => {
                let t = phase(3.0);
                let f_a = if t < 0.1 {
                    0.0
                } else if t < 0.5 {
                    (t - 0.1) / 0.4
                } else if t < 0.6 {
                    1.0
                } else {
                    1.0 - (t - 0.6) / 0.4
                };
                if x < r_w * f_a { color_a } else { color_b }
            }
        }
    }

    fn eval_f3_blocks(&self, x: f32, params: &FiveRowsStrimerParams) -> Rgb {
        let size = self.last_block_size.max(5.0);
        for (i, &yi) in self.blocks_y.iter().enumerate() {
            if x >= yi && x < yi + size {
                let hue = if params.rainbow_stack && params.color_cycle_enabled {
                    (i as f32) * (params.rainbow_speed / 50.0) * size + self.global_cycle
                } else if params.rainbow_stack {
                    (i as f32) * (params.rainbow_speed / 50.0) * size
                } else if params.color_cycle_enabled {
                    self.global_cycle
                } else {
                    return params.block_color;
                };
                return Rgb::from_hsv(hue.rem_euclid(360.0), 1.0, 1.0);
            }
        }
        params.background_color
    }

    fn eval_f5_stripes(&self, x: f32, params: &FiveRowsStrimerParams) -> Rgb {
        let thick = params.bar_thickness.max(1.0);
        let spacing = params.bar_spacing.max(0.0);
        let step = thick + spacing;
        let cycle = step * 8.0;
        let norm_offset = self.offset_listras.rem_euclid(cycle);
        let pos = (x + norm_offset).rem_euclid(cycle);
        let idx = (pos / step).floor() as usize % 8;
        let local = pos - (idx as f32) * step;
        if local < thick {
            params.colors[idx]
        } else {
            params.bg_color_bottom
        }
    }
}

fn sample_stops(stops: &[(f32, Rgb)], u: f32) -> Rgb {
    if stops.is_empty() {
        return Rgb::BLACK;
    }
    if u <= stops[0].0 {
        return stops[0].1;
    }
    for win in stops.windows(2) {
        let (p0, c0) = win[0];
        let (p1, c1) = win[1];
        if u <= p1 {
            let span = (p1 - p0).max(1e-5);
            return c0.lerp(c1, (u - p0) / span);
        }
    }
    stops[stops.len() - 1].1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_sub_effects_and_rows_evaluate_cleanly() {
        let mut params = FiveRowsStrimerParams::preset_branco();
        let mut state = FiveRowsStrimerState::new();
        for _ in 0..30 {
            state.step(1.0 / 30.0, &params);
        }

        let sub_effects = [
            RowSubEffect::Static1,
            RowSubEffect::Static2,
            RowSubEffect::Alternate,
            RowSubEffect::Wave,
            RowSubEffect::Swirl,
            RowSubEffect::Pulse,
            RowSubEffect::Shift,
        ];
        for e in sub_effects {
            params.effect_left_big = e;
            params.effect_right_big = e;
            let _ = state.eval_pixel(10.0, 10.0, &params);
            let _ = state.eval_pixel(200.0, 55.0, &params);
            let _ = state.eval_pixel(150.0, 100.0, &params);
            let _ = state.eval_pixel(150.0, 140.0, &params);
            let _ = state.eval_pixel(150.0, 180.0, &params);
        }
    }

    #[test]
    fn f2_is_horizontally_mirrored() {
        let mut params = FiveRowsStrimerParams::preset_branco();
        params.effect_left_big = RowSubEffect::Shift;
        params.effect_right_big = RowSubEffect::Shift;
        params.effect_c = params.effect_a;
        params.effect_d = params.effect_b;
        params.effect_speed2 = params.effect_speed1;

        let mut state = FiveRowsStrimerState::new();
        state.elapsed_ms = 250.0;
        let left_f1 = state.eval_pixel(10.0, 10.0, &params);
        let right_f2 = state.eval_pixel(CANVAS_WIDTH - 10.0, 50.0, &params);
        assert_eq!(left_f1, right_f2);
    }

    #[test]
    fn f5_stripes_cycle_with_colors() {
        let params = FiveRowsStrimerParams::preset_laranja();
        let state = FiveRowsStrimerState::new();
        // Índice 0 deve ser cor laranja (dentro de bar_thickness=20)
        assert_eq!(state.eval_pixel(5.0, 180.0, &params), params.colors[0]);
        // Entre 20..95 deve ser bg_color_bottom (preto)
        assert_eq!(
            state.eval_pixel(50.0, 180.0, &params),
            params.bg_color_bottom
        );
        // Índice 5 em x = 5 * (20 + 75) -> wrap, usar x=0 com offset 5*95
        let mut s2 = FiveRowsStrimerState::new();
        s2.offset_listras = 5.0 * 95.0;
        assert_eq!(s2.eval_pixel(5.0, 180.0, &params), params.colors[5]);
    }
}
