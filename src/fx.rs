//! CPU video effects and transitions operating on RGBA buffers.
use crate::model::{Fx, Trans};

fn box_blur(buf: &mut [u8], tmp: &mut Vec<u8>, w: usize, h: usize, r: usize) {
    if r == 0 || w < 2 || h < 2 {
        return;
    }
    tmp.clear();
    tmp.extend_from_slice(buf);
    let n = (2 * r + 1) as u32;
    // horizontal: buf -> tmp
    for y in 0..h {
        let row = y * w * 4;
        for c in 0..3 {
            let mut sum: u32 = 0;
            for k in 0..=2 * r {
                let x = k.saturating_sub(r).min(w - 1);
                sum += buf[row + x * 4 + c] as u32;
            }
            for x in 0..w {
                tmp[row + x * 4 + c] = (sum / n) as u8;
                let add = (x + r + 1).min(w - 1);
                let sub = x.saturating_sub(r);
                sum = sum + buf[row + add * 4 + c] as u32 - buf[row + sub * 4 + c] as u32;
            }
        }
    }
    // vertical: tmp -> buf
    for x in 0..w {
        for c in 0..3 {
            let mut sum: u32 = 0;
            for k in 0..=2 * r {
                let y = k.saturating_sub(r).min(h - 1);
                sum += tmp[(y * w + x) * 4 + c] as u32;
            }
            for y in 0..h {
                buf[(y * w + x) * 4 + c] = (sum / n) as u8;
                let add = (y + r + 1).min(h - 1);
                let sub = y.saturating_sub(r);
                sum = sum + tmp[(add * w + x) * 4 + c] as u32 - tmp[(sub * w + x) * 4 + c] as u32;
            }
        }
    }
}

fn luma(p: &[u8]) -> f32 {
    (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32) / 255.0
}

/// Applies one effect in place. `tmp` is reusable scratch storage.
pub fn apply(fx: &Fx, buf: &mut [u8], tmp: &mut Vec<u8>, w: usize, h: usize) {
    match fx {
        Fx::Blur(r) => {
            let r = ((*r * w as f32 / 1920.0).round() as usize).clamp(1, 60);
            for _ in 0..2 {
                box_blur(buf, tmp, w, h, r);
            }
        }
        Fx::Sharpen(a) => {
            let mut bl = buf.to_vec();
            box_blur(&mut bl, tmp, w, h, 1);
            for (d, b) in buf.chunks_exact_mut(4).zip(bl.chunks_exact(4)) {
                for c in 0..3 {
                    d[c] = (d[c] as f32 + (d[c] as f32 - b[c] as f32) * a * 2.0).clamp(0.0, 255.0) as u8;
                }
            }
        }
        Fx::Vignette(a) => {
            let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
            let md = (cx * cx + cy * cy).sqrt();
            for y in 0..h {
                let dy = y as f32 - cy;
                for x in 0..w {
                    let dx = x as f32 - cx;
                    let d = (dx * dx + dy * dy).sqrt() / md;
                    let k = 1.0 - a * d * d * 1.4;
                    let i = (y * w + x) * 4;
                    for c in 0..3 {
                        buf[i + c] = (buf[i + c] as f32 * k.max(0.0)) as u8;
                    }
                }
            }
        }
        Fx::Invert => buf.chunks_exact_mut(4).for_each(|p| (0..3).for_each(|c| p[c] = 255 - p[c])),
        Fx::Mono => buf.chunks_exact_mut(4).for_each(|p| {
            let l = (luma(p) * 255.0) as u8;
            p[0] = l;
            p[1] = l;
            p[2] = l;
        }),
        Fx::Sepia(a) => buf.chunks_exact_mut(4).for_each(|p| {
            let (r, g, b) = (p[0] as f32, p[1] as f32, p[2] as f32);
            let sr = (0.393 * r + 0.769 * g + 0.189 * b).min(255.0);
            let sg = (0.349 * r + 0.686 * g + 0.168 * b).min(255.0);
            let sb = (0.272 * r + 0.534 * g + 0.131 * b).min(255.0);
            p[0] = (r + (sr - r) * a) as u8;
            p[1] = (g + (sg - g) * a) as u8;
            p[2] = (b + (sb - b) * a) as u8;
        }),
        Fx::Pixelate(s) => {
            let s = ((*s * w as f32 / 1920.0) as usize).max(2);
            for by in (0..h).step_by(s) {
                for bx in (0..w).step_by(s) {
                    let i = (by * w + bx) * 4;
                    let px = [buf[i], buf[i + 1], buf[i + 2]];
                    for y in by..(by + s).min(h) {
                        for x in bx..(bx + s).min(w) {
                            let j = (y * w + x) * 4;
                            buf[j..j + 3].copy_from_slice(&px);
                        }
                    }
                }
            }
        }
        Fx::MirrorH => {
            for y in 0..h {
                for x in 0..w / 2 {
                    let (a, b) = ((y * w + x) * 4, (y * w + (w - 1 - x)) * 4);
                    for c in 0..3 {
                        buf[b + c] = buf[a + c];
                    }
                }
            }
        }
        Fx::FlipV => {
            for y in 0..h / 2 {
                for x in 0..w * 4 {
                    buf.swap(y * w * 4 + x, (h - 1 - y) * w * 4 + x);
                }
            }
        }
        Fx::Posterize(n) => {
            let n = n.max(2.0);
            buf.chunks_exact_mut(4).for_each(|p| {
                for c in 0..3 {
                    p[c] = ((p[c] as f32 / 255.0 * (n - 1.0)).round() / (n - 1.0) * 255.0) as u8;
                }
            });
        }
        Fx::Noise(a) => {
            let mut s: u32 = 0x9E3779B9;
            buf.chunks_exact_mut(4).for_each(|p| {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                let n = ((s & 0xff) as f32 - 128.0) * a;
                for c in 0..3 {
                    p[c] = (p[c] as f32 + n).clamp(0.0, 255.0) as u8;
                }
            });
        }
        Fx::Glow(a) => {
            let mut blurred = buf.to_vec();
            let r = ((12.0 * w as f32 / 1920.0) as usize).max(2);
            box_blur(&mut blurred, tmp, w, h, r);
            box_blur(&mut blurred, tmp, w, h, r);
            for (d, b) in buf.chunks_exact_mut(4).zip(blurred.chunks_exact(4)) {
                for c in 0..3 {
                    let s = 1.0 - (1.0 - d[c] as f32 / 255.0) * (1.0 - b[c] as f32 / 255.0 * a);
                    d[c] = (s * 255.0) as u8;
                }
            }
        }
        Fx::EdgeDetect => {
            tmp.clear();
            tmp.extend_from_slice(buf);
            for y in 1..h.saturating_sub(1) {
                for x in 1..w.saturating_sub(1) {
                    let l = |xx: usize, yy: usize| luma(&tmp[(yy * w + xx) * 4..]);
                    let gx = l(x + 1, y) - l(x - 1, y);
                    let gy = l(x, y + 1) - l(x, y - 1);
                    let v = ((gx * gx + gy * gy).sqrt() * 3.0).min(1.0) * 255.0;
                    let i = (y * w + x) * 4;
                    buf[i] = v as u8;
                    buf[i + 1] = v as u8;
                    buf[i + 2] = v as u8;
                }
            }
        }
        Fx::ChromaKey { color, tol } => {
            let kc = [color[0] as f32, color[1] as f32, color[2] as f32];
            let t = tol * 441.0;
            // Keyed pixels are replaced with transparent black marker alpha=0.
            buf.chunks_exact_mut(4).for_each(|p| {
                let d = ((p[0] as f32 - kc[0]).powi(2) + (p[1] as f32 - kc[1]).powi(2) + (p[2] as f32 - kc[2]).powi(2)).sqrt();
                if d < t {
                    p[3] = 0;
                } else if d < t * 1.3 {
                    p[3] = (((d - t) / (t * 0.3)) * 255.0) as u8;
                }
            });
        }
        Fx::LumaKey { thresh } => buf.chunks_exact_mut(4).for_each(|p| {
            if luma(p) < *thresh {
                p[3] = 0;
            }
        }),
        Fx::Crop(a) => {
            let cx = (*a * w as f32 / 2.0) as usize;
            let cy = (*a * h as f32 / 2.0) as usize;
            for y in 0..h {
                for x in 0..w {
                    if x < cx || x >= w - cx || y < cy || y >= h - cy {
                        buf[(y * w + x) * 4 + 3] = 0;
                    }
                }
            }
        }
        Fx::Wave(a) => {
            tmp.clear();
            tmp.extend_from_slice(buf);
            for y in 0..h {
                let off = ((y as f32 / 20.0).sin() * a * w as f32 / 1920.0) as isize;
                for x in 0..w {
                    let sx = (x as isize + off).clamp(0, w as isize - 1) as usize;
                    let (d, s) = ((y * w + x) * 4, (y * w + sx) * 4);
                    buf[d..d + 3].copy_from_slice(&tmp[s..s + 3]);
                }
            }
        }
        Fx::RgbSplit(a) => {
            tmp.clear();
            tmp.extend_from_slice(buf);
            let o = (*a * w as f32 / 1920.0) as usize;
            for y in 0..h {
                for x in 0..w {
                    let d = (y * w + x) * 4;
                    buf[d] = tmp[(y * w + (x + o).min(w - 1)) * 4];
                    buf[d + 2] = tmp[(y * w + x.saturating_sub(o)) * 4 + 2];
                }
            }
        }
    }
}

/// Transition visibility for a pixel at (x,y) given progress p (0 hidden .. 1 fully shown).
/// Returns coverage 0..1.
pub fn coverage(kind: Trans, p: f32, x: usize, y: usize, w: usize, h: usize) -> f32 {
    let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
    let edge = |v: f32| ((v) * 40.0).clamp(0.0, 1.0);
    match kind {
        Trans::Dissolve | Trans::DipBlack | Trans::DipWhite | Trans::ZoomIn => p,
        Trans::PushLeft | Trans::SlideLeft => 1.0,
        Trans::WipeLeft => edge(p * 1.02 - fx),
        Trans::WipeDown => edge(p * 1.02 - fy),
        Trans::Iris => {
            let (dx, dy) = (fx - 0.5, (fy - 0.5) * h as f32 / w as f32);
            let r = (dx * dx + dy * dy).sqrt();
            edge((p * 0.6 - r) * 3.0 + 0.0)
        }
        Trans::BarnDoors => edge(p * 0.52 - (fx - 0.5).abs()),
    }
}

/// Horizontal pixel offset applied to the clip for push/slide.
pub fn offset(kind: Trans, p: f32, w: usize) -> isize {
    match kind {
        Trans::PushLeft | Trans::SlideLeft => ((1.0 - p) * w as f32) as isize,
        _ => 0,
    }
}
