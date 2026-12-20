use crate::grading::Lut;
use crate::media::FrameProvider;
use crate::model::*;
use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use std::collections::HashMap;

struct Sprite {
    w: usize,
    h: usize,
    cov: Vec<u8>,
}

#[derive(PartialEq)]
struct TextKey {
    text: String,
    size: f32,
    bold: bool,
}

/// CPU compositor shared by the preview and the exporter.
pub struct Renderer {
    pub w: usize,
    pub h: usize,
    pub buf: Vec<u8>,
    scratch: Vec<u8>,
    tmp: Vec<u8>,
    lut: Lut,
    font: Option<FontArc>,
    text_cache: HashMap<Id, (TextKey, Sprite)>,
}

impl Renderer {
    pub fn new(font_bytes: Option<Vec<u8>>) -> Self {
        Self {
            w: 0,
            h: 0,
            buf: Vec::new(),
            scratch: Vec::new(),
            tmp: Vec::new(),
            lut: Lut::default(),
            font: font_bytes.and_then(|b| FontArc::try_from_vec(b).ok()),
            text_cache: HashMap::new(),
        }
    }

    pub fn resize(&mut self, w: usize, h: usize) {
        if self.w != w || self.h != h {
            self.w = w;
            self.h = h;
            self.buf.resize(w * h * 4, 0);
            self.text_cache.clear();
        }
    }

    pub fn render(&mut self, p: &Project, t: f64, prov: &mut dyn FrameProvider) {
        for px in self.buf.chunks_exact_mut(4) {
            px.copy_from_slice(&[0, 0, 0, 255]);
        }
        for ti in 0..p.tracks.len() {
            let tr = &p.tracks[ti];
            if tr.kind != TrackKind::Video || tr.muted {
                continue;
            }
            let Some(clip) = p.clip_at(ti, t) else { continue };
            match &clip.kind {
                ClipKind::Media(mid) => {
                    if let Some(item) = p.media(*mid) {
                        self.draw_media(item, clip, t, prov);
                    }
                }
                ClipKind::Graphics(comp) => {
                    if clip.x.adjustment {
                        self.draw_adjustment(clip);
                        continue;
                    }
                    let ct = (t - clip.start) as f32;
                    self.draw_comp(comp, ct, clip.opacity);
                }
            }
        }
    }

    /// Adjustment layer: grade + effects applied to everything composited below it.
    fn draw_adjustment(&mut self, clip: &Clip) {
        let (w, h) = (self.w, self.h);
        self.scratch.clear();
        self.scratch.extend_from_slice(&self.buf);
        if !clip.grade.is_identity() {
            clip.grade.build_lut(&mut self.lut);
            self.lut.apply(&mut self.scratch);
        }
        for e in &clip.x.fx {
            crate::fx::apply(e, &mut self.scratch, &mut self.tmp, w, h);
        }
        let opq = (clip.opacity.clamp(0.0, 1.0) * 256.0) as u32;
        for (d, s) in self.buf.chunks_exact_mut(4).zip(self.scratch.chunks_exact(4)) {
            for c in 0..3 {
                d[c] = ((d[c] as u32 * (256 - opq) + s[c] as u32 * opq) >> 8) as u8;
            }
        }
    }

    fn draw_media(&mut self, item: &MediaItem, clip: &Clip, t: f64, prov: &mut dyn FrameProvider) {
        let rel = t - clip.start;
        let rel = if clip.x.reverse { (clip.duration - rel - 1e-3).max(0.0) } else { rel };
        let src_t = clip.src_in + rel * clip.x.speed;
        let Some(frame) = prov.frame(item, src_t, self.w, self.h) else { return };
        let (fw, fh) = (frame.w.min(self.w), frame.h.min(self.h));
        let ox = (self.w - fw) / 2;
        let oy = (self.h - fh) / 2;
        let graded = !clip.grade.is_identity();
        let needs_copy = graded || !clip.x.fx.is_empty();
        if needs_copy {
            self.scratch.clear();
            self.scratch.extend_from_slice(&frame.rgba[..frame.w * frame.h * 4]);
            if graded {
                clip.grade.build_lut(&mut self.lut);
                self.lut.apply(&mut self.scratch);
            }
            for e in &clip.x.fx {
                crate::fx::apply(e, &mut self.scratch, &mut self.tmp, frame.w, frame.h);
            }
        }
        let src: &[u8] = if needs_copy { &self.scratch } else { &frame.rgba };
        let mut op = clip.opacity.clamp(0.0, 1.0);
        let trans = self.active_transition(clip, t);
        let (mut tk, mut tp, mut dip) = (None, 1.0f32, None);
        if let Some((k, p)) = trans {
            tk = Some(k);
            tp = p;
            match k {
                Trans::DipBlack => dip = Some(0.0f32),
                Trans::DipWhite => dip = Some(255.0),
                _ => {}
            }
        }
        if let Some(k) = tk {
            if matches!(k, Trans::Dissolve | Trans::ZoomIn) {
                op *= tp;
            }
        }
        let blend = clip.x.blend;
        let has_key = clip.x.fx.iter().any(|e| matches!(e, Fx::ChromaKey { .. } | Fx::LumaKey { .. } | Fx::Crop(_)));
        let simple = blend == Blend::Normal && tk.is_none_or(|k| matches!(k, Trans::Dissolve | Trans::ZoomIn)) && !has_key;
        let opq = (op * 256.0) as u32;
        let w = self.w;
        for y in 0..fh {
            let s = &src[y * frame.w * 4..y * frame.w * 4 + fw * 4];
            let d0 = ((oy + y) * w + ox) * 4;
            let d = &mut self.buf[d0..d0 + fw * 4];
            if simple {
                if opq >= 256 {
                    d.copy_from_slice(s);
                } else {
                    for (dp, sp) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
                        for c in 0..3 {
                            dp[c] = ((dp[c] as u32 * (256 - opq) + sp[c] as u32 * opq) >> 8) as u8;
                        }
                    }
                }
                continue;
            }
            let off = tk.map(|k| crate::fx::offset(k, tp, fw)).unwrap_or(0);
            for x in 0..fw {
                let sx = x as isize - off;
                if sx < 0 || sx >= fw as isize {
                    continue;
                }
                let sp = &s[sx as usize * 4..sx as usize * 4 + 4];
                let mut a = op * sp[3] as f32 / 255.0;
                if let Some(k) = tk {
                    a *= crate::fx::coverage(k, tp, x, y, fw, fh);
                }
                if a <= 0.0 {
                    continue;
                }
                let dp = &mut d[x * 4..x * 4 + 4];
                for c in 0..3 {
                    let mut sv = sp[c] as f32;
                    if let Some(dc) = dip {
                        sv = dc + (sv - dc) * tp;
                    }
                    let dv = dp[c] as f32;
                    let m = if blend == Blend::Normal { sv } else { blend.mix(dv / 255.0, sv / 255.0) * 255.0 };
                    dp[c] = (dv + (m - dv) * a) as u8;
                }
            }
        }
    }

    /// Returns (transition, progress 0..1) if `t` falls inside a clip's in/out transition.
    fn active_transition(&self, clip: &Clip, t: f64) -> Option<(Trans, f32)> {
        if let Some((k, d)) = clip.x.trans_in {
            let r = t - clip.start;
            if d > 0.0 && r < d {
                return Some((k, (r / d) as f32));
            }
        }
        if let Some((k, d)) = clip.x.trans_out {
            let r = clip.end() - t;
            if d > 0.0 && r < d {
                return Some((k, (r / d) as f32));
            }
        }
        None
    }

    fn sprite_for(&mut self, layer: &Layer, rs: f32) -> Option<&Sprite> {
        let LayerKind::Text { text, size, bold, .. } = &layer.kind else { return None };
        let key = TextKey { text: text.clone(), size: *size * rs, bold: *bold };
        let stale = self.text_cache.get(&layer.id).map(|(k, _)| *k != key).unwrap_or(true);
        if stale {
            let font = self.font.as_ref()?;
            let sp = rasterize_text(font, &key);
            self.text_cache.insert(layer.id, (key, sp));
        }
        self.text_cache.get(&layer.id).map(|(_, s)| s)
    }

    fn draw_comp(&mut self, comp: &Comp, t: f32, clip_opacity: f32) {
        let rs = self.w as f32 / PROJ_W;
        for layer in &comp.layers {
            if !layer.active(t) {
                continue;
            }
            let lt = t;
            let op = (layer.opacity.eval(lt) / 100.0).clamp(0.0, 1.0) * clip_opacity;
            let sc = layer.scale.eval(lt) / 100.0;
            if op <= 0.0 || sc.abs() < 1e-4 {
                continue;
            }
            let (px, py) = (layer.pos_x.eval(lt) * rs, layer.pos_y.eval(lt) * rs);
            let rot = layer.rotation.eval(lt).to_radians();
            let color = layer.color();
            let (half_w, half_h, kind_tag) = match &layer.kind {
                LayerKind::Text { .. } => match self.sprite_for(layer, rs) {
                    Some(s) => (s.w as f32 / 2.0, s.h as f32 / 2.0, 0),
                    None => continue,
                },
                LayerKind::Rect { w, h, .. } => (w * rs / 2.0, h * rs / 2.0, 1),
                LayerKind::Ellipse { w, h, .. } => (w * rs / 2.0, h * rs / 2.0, 2),
            };
            let radius = if let LayerKind::Rect { radius, .. } = &layer.kind { *radius * rs } else { 0.0 };
            let (sin, cos) = rot.sin_cos();
            let ex = (half_w * cos.abs() + half_h * sin.abs()) * sc.abs() + 2.0;
            let ey = (half_w * sin.abs() + half_h * cos.abs()) * sc.abs() + 2.0;
            let x0 = ((px - ex).floor().max(0.0)) as usize;
            let x1 = ((px + ex).ceil().min(self.w as f32)) as usize;
            let y0 = ((py - ey).floor().max(0.0)) as usize;
            let y1 = ((py + ey).ceil().min(self.h as f32)) as usize;
            if x0 >= x1 || y0 >= y1 {
                continue;
            }
            let sprite = if kind_tag == 0 { self.text_cache.get(&layer.id).map(|(_, s)| s) } else { None };
            let inv = 1.0 / sc;
            let w = self.w;
            for y in y0..y1 {
                for x in x0..x1 {
                    let dx = x as f32 + 0.5 - px;
                    let dy = y as f32 + 0.5 - py;
                    let lx = (dx * cos + dy * sin) * inv;
                    let ly = (-dx * sin + dy * cos) * inv;
                    let cov = match kind_tag {
                        0 => {
                            let s = sprite.unwrap();
                            sample_cov(s, lx + half_w, ly + half_h)
                        }
                        1 => {
                            let r = radius.min(half_w).min(half_h);
                            let qx = lx.abs() - (half_w - r);
                            let qy = ly.abs() - (half_h - r);
                            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
                            (0.5 - d * sc.abs()).clamp(0.0, 1.0)
                        }
                        _ => {
                            let k = ((lx / half_w.max(0.5)).powi(2) + (ly / half_h.max(0.5)).powi(2)).sqrt();
                            let d = (k - 1.0) * half_w.min(half_h);
                            (0.5 - d * sc.abs()).clamp(0.0, 1.0)
                        }
                    };
                    let a = cov * op;
                    if a <= 0.0 {
                        continue;
                    }
                    let i = (y * w + x) * 4;
                    let d = &mut self.buf[i..i + 3];
                    for c in 0..3 {
                        let dv = d[c] as f32;
                        let sv = color[c] as f32;
                        let m = layer.blend.mix(dv / 255.0, sv / 255.0) * 255.0;
                        let v = dv + (m - dv) * a;
                        d[c] = v.clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }
}

fn sample_cov(s: &Sprite, x: f32, y: f32) -> f32 {
    let (x, y) = (x - 0.5, y - 0.5);
    if x < -1.0 || y < -1.0 || x >= s.w as f32 || y >= s.h as f32 {
        return 0.0;
    }
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let get = |ix: i32, iy: i32| -> f32 {
        if ix < 0 || iy < 0 || ix >= s.w as i32 || iy >= s.h as i32 {
            0.0
        } else {
            s.cov[iy as usize * s.w + ix as usize] as f32 / 255.0
        }
    };
    let (ix, iy) = (x0 as i32, y0 as i32);
    let a = get(ix, iy) * (1.0 - fx) + get(ix + 1, iy) * fx;
    let b = get(ix, iy + 1) * (1.0 - fx) + get(ix + 1, iy + 1) * fx;
    a * (1.0 - fy) + b * fy
}

fn rasterize_text(font: &FontArc, key: &TextKey) -> Sprite {
    let scale = PxScale::from(key.size.max(1.0));
    let sf = font.as_scaled(scale);
    let pad = 4.0;
    let embolden = if key.bold { (key.size / 40.0).max(0.6) } else { 0.0 };
    let lines: Vec<&str> = key.text.lines().collect();
    let line_h = sf.height() + sf.line_gap();
    let mut width = 0.0f32;
    for l in &lines {
        let mut x = 0.0;
        for ch in l.chars() {
            x += sf.h_advance(font.glyph_id(ch));
        }
        width = width.max(x);
    }
    let w = (width + pad * 2.0 + embolden * 2.0).ceil().max(2.0) as usize;
    let h = (line_h * lines.len().max(1) as f32 + pad * 2.0).ceil().max(2.0) as usize;
    let mut cov = vec![0u8; w * h];
    let offsets: &[f32] = if key.bold { &[-0.5, 0.5] } else { &[0.0] };
    for (li, l) in lines.iter().enumerate() {
        let lw: f32 = l.chars().map(|c| sf.h_advance(font.glyph_id(c))).sum();
        let mut x = pad + embolden + (width - lw) / 2.0;
        let base = pad + li as f32 * line_h + sf.ascent();
        for ch in l.chars() {
            let id = font.glyph_id(ch);
            for off in offsets {
                let g = id.with_scale_and_position(scale, ab_glyph::point(x + off * embolden, base));
                if let Some(og) = font.outline_glyph(g) {
                    let b = og.px_bounds();
                    og.draw(|gx, gy, c| {
                        let px = b.min.x as i32 + gx as i32;
                        let py = b.min.y as i32 + gy as i32;
                        if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                            let i = py as usize * w + px as usize;
                            cov[i] = cov[i].max((c * 255.0) as u8);
                        }
                    });
                }
            }
            x += sf.h_advance(id);
        }
    }
    Sprite { w, h, cov }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::StillCache;

    struct P(StillCache);
    impl FrameProvider for P {
        fn frame(&mut self, item: &MediaItem, _t: f64, bw: usize, bh: usize) -> Option<std::sync::Arc<crate::media::Frame>> {
            self.0.get(item, bw, bh)
        }
    }

    #[test]
    fn renders_bars_and_grade_changes_output() {
        let mut p = Project::sample();
        let mut r = Renderer::new(None);
        r.resize(320, 180);
        let mut prov = P(StillCache::default());
        r.render(&p, 0.1, &mut prov);
        let before = r.buf.clone();
        assert_ne!(&before[..64], &vec![0u8; 64][..]);
        p.tracks[0].clips[0].grade.saturation = -1.0;
        r.render(&p, 0.1, &mut prov);
        assert_ne!(before, r.buf);
    }

    #[test]
    fn shape_layer_draws_pixels() {
        let mut p = Project::empty();
        let mut comp = Comp::default();
        let id = p.new_id();
        comp.layers.push(Layer::new(id, "r", LayerKind::Rect { w: 400.0, h: 400.0, radius: 0.0, color: [255, 0, 0] }, 5.0));
        p.add_graphics_clip(comp, "g", 0.0, 5.0).unwrap();
        let mut r = Renderer::new(None);
        r.resize(192, 108);
        r.render(&p, 1.0, &mut P(StillCache::default()));
        let c = (54 * 192 + 96) * 4;
        assert_eq!(&r.buf[c..c + 3], &[255, 0, 0]);
    }
}
