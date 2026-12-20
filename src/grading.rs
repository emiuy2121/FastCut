use serde::{Deserialize, Serialize};

/// A color wheel: `x`,`y` is the hue/strength offset in the unit disc, `lum` shifts brightness.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, Default)]
pub struct Wheel {
    pub x: f32,
    pub y: f32,
    pub lum: f32,
}

impl Wheel {
    /// RGB offsets (sum to zero) derived from the wheel position, plus luminance.
    pub fn rgb(&self) -> [f32; 3] {
        let r = (self.x * self.x + self.y * self.y).sqrt().min(1.0);
        if r < 1e-5 {
            return [self.lum; 3];
        }
        let a = self.y.atan2(self.x);
        let k = r * 0.5;
        let third = std::f32::consts::TAU / 3.0;
        [
            self.lum + k * a.cos(),
            self.lum + k * (a - third).cos(),
            self.lum + k * (a + third).cos(),
        ]
    }
}

pub const CURVE_POINTS: usize = 5;
pub const CURVE_IDENTITY: [f32; CURVE_POINTS] = [0.0, 0.25, 0.5, 0.75, 1.0];

/// Lumetri-style per-clip grade. All sliders are zero at identity.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Grade {
    pub exposure: f32,    // -4..4 stops
    pub contrast: f32,    // -1..1
    pub highlights: f32,  // -1..1
    pub shadows: f32,     // -1..1
    pub whites: f32,      // -1..1
    pub blacks: f32,      // -1..1
    pub temperature: f32, // -1..1 (cool..warm)
    pub tint: f32,        // -1..1 (green..magenta)
    pub saturation: f32,  // -1..1
    pub vibrance: f32,    // -1..1
    pub fade: f32,        // 0..1 (lifted blacks)
    pub wheels: [Wheel; 3], // shadows, midtones, highlights
    /// Curves: master, red, green, blue. Y values at x = 0, .25, .5, .75, 1.
    pub curves: [[f32; CURVE_POINTS]; 4],
}

impl Default for Grade {
    fn default() -> Self {
        Self {
            exposure: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            whites: 0.0,
            blacks: 0.0,
            temperature: 0.0,
            tint: 0.0,
            saturation: 0.0,
            vibrance: 0.0,
            fade: 0.0,
            wheels: [Wheel::default(); 3],
            curves: [CURVE_IDENTITY; 4],
        }
    }
}

pub struct Preset {
    pub name: &'static str,
    pub build: fn() -> Grade,
}

pub const PRESETS: &[Preset] = &[
    Preset { name: "None", build: Grade::default },
    Preset {
        name: "Cinematic Teal & Orange",
        build: || {
            let mut g = Grade::default();
            g.contrast = 0.2;
            g.saturation = 0.1;
            g.wheels[0] = Wheel { x: -0.6, y: -0.25, lum: 0.0 };
            g.wheels[2] = Wheel { x: 0.6, y: 0.2, lum: 0.0 };
            g
        },
    },
    Preset {
        name: "Warm Sunset",
        build: || {
            let mut g = Grade::default();
            g.temperature = 0.45;
            g.tint = 0.1;
            g.exposure = 0.1;
            g.saturation = 0.2;
            g
        },
    },
    Preset {
        name: "Cold Thriller",
        build: || {
            let mut g = Grade::default();
            g.temperature = -0.4;
            g.contrast = 0.25;
            g.saturation = -0.2;
            g.shadows = -0.2;
            g
        },
    },
    Preset {
        name: "Faded Film",
        build: || {
            let mut g = Grade::default();
            g.fade = 0.25;
            g.contrast = -0.1;
            g.saturation = -0.25;
            g.temperature = 0.1;
            g
        },
    },
    Preset {
        name: "Black & White",
        build: || {
            let mut g = Grade::default();
            g.saturation = -1.0;
            g.contrast = 0.25;
            g
        },
    },
    Preset {
        name: "High Contrast Punch",
        build: || {
            let mut g = Grade::default();
            g.contrast = 0.45;
            g.blacks = -0.2;
            g.whites = 0.15;
            g.vibrance = 0.4;
            g
        },
    },
];

impl Grade {
    pub fn is_identity(&self) -> bool {
        *self == Grade::default()
    }

    pub fn build_lut(&self, lut: &mut Lut) {
        let curves_id = self.curves == [CURVE_IDENTITY; 4];
        let master = if curves_id { None } else { Some(curve_table(&self.curves[0])) };
        let rc = if curves_id { None } else { Some(curve_table(&self.curves[1])) };
        let gc = if curves_id { None } else { Some(curve_table(&self.curves[2])) };
        let bc = if curves_id { None } else { Some(curve_table(&self.curves[3])) };
        let chan_curves = [rc, gc, bc];

        let gain_wb = [
            1.0 + self.temperature * 0.30 + self.tint * 0.05,
            1.0 - self.tint * 0.22,
            1.0 - self.temperature * 0.30 + self.tint * 0.05,
        ];
        let exp = 2f32.powf(self.exposure);
        let lift = self.wheels[0].rgb();
        let gamma = self.wheels[1].rgb();
        let gain = self.wheels[2].rgb();

        for c in 0..3 {
            let table = &mut lut.ch[c];
            for (i, out) in table.iter_mut().enumerate() {
                let mut x = i as f32 / 255.0;
                x *= exp * gain_wb[c];
                let xc = x.clamp(0.0, 1.0);
                // tonal range adjustments weighted by luminance region
                let w_sh = (1.0 - xc) * (1.0 - xc);
                let w_hi = xc * xc;
                let w_bl = (1.0 - xc).powi(4);
                let w_wh = xc.powi(4);
                x += self.shadows * 0.25 * w_sh * xc.max(0.15);
                x += self.highlights * 0.25 * w_hi * (1.0 - xc).max(0.15);
                x += self.blacks * 0.12 * w_bl;
                x += self.whites * 0.12 * w_wh;
                x = (x - 0.5) * (1.0 + self.contrast) + 0.5;
                if self.fade > 0.0 {
                    x = x * (1.0 - self.fade * 0.5) + self.fade * 0.15;
                }
                // lift / gamma / gain
                let xl = x.clamp(0.0, 1.0);
                x = xl * (1.0 + gain[c] * 1.5) + lift[c] * 0.5 * (1.0 - xl);
                if x > 0.0 {
                    let g = (1.0 + gamma[c] * 1.2).max(0.1);
                    x = x.powf(1.0 / g);
                }
                let x = x.clamp(0.0, 1.0);
                let mut idx = (x * 255.0 + 0.5) as usize;
                if let Some(m) = &master {
                    idx = m[idx] as usize;
                }
                if let Some(cc) = &chan_curves[c] {
                    idx = cc[idx] as usize;
                }
                *out = idx as u8;
            }
        }
        lut.sat = 1.0 + self.saturation;
        lut.vib = self.vibrance;
        lut.identity = self.is_identity();
    }
}

pub fn curve_eval(y: &[f32; CURVE_POINTS], x01: f32) -> f32 {
    let x = x01.clamp(0.0, 1.0) * (CURVE_POINTS as f32 - 1.0);
    let seg = (x.floor() as usize).min(CURVE_POINTS - 2);
    let f = x - seg as f32;
    let p0 = y[seg.saturating_sub(1)];
    let p1 = y[seg];
    let p2 = y[seg + 1];
    let p3 = y[(seg + 2).min(CURVE_POINTS - 1)];
    // Catmull-Rom
    let v = 0.5
        * ((2.0 * p1)
            + (-p0 + p2) * f
            + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * f * f
            + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * f * f * f);
    v.clamp(0.0, 1.0)
}

fn curve_table(y: &[f32; CURVE_POINTS]) -> [u8; 256] {
    let mut t = [0u8; 256];
    for (i, o) in t.iter_mut().enumerate() {
        *o = (curve_eval(y, i as f32 / 255.0) * 255.0 + 0.5) as u8;
    }
    t
}

/// Precomputed lookup tables plus the per-pixel saturation parameters.
pub struct Lut {
    pub ch: [[u8; 256]; 3],
    pub sat: f32,
    pub vib: f32,
    pub identity: bool,
}

impl Default for Lut {
    fn default() -> Self {
        let mut ident = [0u8; 256];
        for (i, v) in ident.iter_mut().enumerate() {
            *v = i as u8;
        }
        Self { ch: [ident; 3], sat: 1.0, vib: 0.0, identity: true }
    }
}

impl Lut {
    /// Applies the grade in place to an RGBA8 buffer (alpha untouched).
    pub fn apply(&self, rgba: &mut [u8]) {
        if self.identity {
            return;
        }
        let [lr, lg, lb] = &self.ch;
        let do_sat = (self.sat - 1.0).abs() > 1e-4 || self.vib.abs() > 1e-4;
        for px in rgba.chunks_exact_mut(4) {
            let mut r = lr[px[0] as usize] as f32;
            let mut g = lg[px[1] as usize] as f32;
            let mut b = lb[px[2] as usize] as f32;
            if do_sat {
                let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                let mx = r.max(g).max(b);
                let mn = r.min(g).min(b);
                let cur = if mx > 0.0 { (mx - mn) / mx } else { 0.0 };
                let s = (self.sat * (1.0 + self.vib * (1.0 - cur))).max(0.0);
                r = l + (r - l) * s;
                g = l + (g - l) * s;
                b = l + (b - l) * s;
            }
            px[0] = r.clamp(0.0, 255.0) as u8;
            px[1] = g.clamp(0.0, 255.0) as u8;
            px[2] = b.clamp(0.0, 255.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(g: &Grade, px: [u8; 4]) -> [u8; 4] {
        let mut l = Lut::default();
        g.build_lut(&mut l);
        let mut b = px;
        l.apply(&mut b);
        b
    }

    #[test]
    fn identity_is_noop() {
        let g = Grade::default();
        assert_eq!(run(&g, [10, 120, 250, 255]), [10, 120, 250, 255]);
    }

    #[test]
    fn exposure_brightens_and_contrast_expands() {
        let mut g = Grade::default();
        g.exposure = 1.0;
        assert!(run(&g, [60, 60, 60, 255])[0] > 100);
        let mut g = Grade::default();
        g.contrast = 0.5;
        let out = run(&g, [200, 200, 200, 255]);
        assert!(out[0] > 200);
    }

    #[test]
    fn desaturate_makes_gray() {
        let mut g = Grade::default();
        g.saturation = -1.0;
        let o = run(&g, [200, 40, 40, 255]);
        assert!((o[0] as i32 - o[1] as i32).abs() <= 1 && (o[1] as i32 - o[2] as i32).abs() <= 1);
    }

    #[test]
    fn warm_temperature_shifts_red_over_blue() {
        let mut g = Grade::default();
        g.temperature = 0.5;
        let o = run(&g, [128, 128, 128, 255]);
        assert!(o[0] > o[2]);
    }
}
