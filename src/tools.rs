//! Scopes, history/markers panels and ffmpeg-powered analysis tools
//! (silence / scene detection, silence removal, captions / SRT).
use crate::app::{App, Msg};
use crate::media;
use crate::model::*;
use crate::ui_kit::*;
use eframe::egui::{self, Color32};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ScopeMode {
    Histogram,
    Waveform,
    Vectorscope,
    Parade,
}

#[derive(Default)]
pub struct ToolsState {
    pub scopes: bool,
    pub history: bool,
    pub markers: bool,
    pub captions: bool,
    pub mixer: bool,
    pub scope_mode: Option<ScopeMode>,
    pub scope_tex: Option<egui::TextureHandle>,
    pub sil_db: f32,
    pub sil_len: f32,
    pub compare: bool,
    pub busy: bool,
}

pub enum Detect {
    Silence(Id, Vec<(f64, f64)>),
    Scenes(Id, Vec<f64>),
}

const SW: usize = 256;
const SH: usize = 160;

fn scope_image(mode: ScopeMode, buf: &[u8], w: usize, h: usize) -> egui::ColorImage {
    let mut img = vec![0u32; SW * SH * 3]; // accumulation per channel plane
    let mut px = vec![Color32::from_rgb(12, 12, 12); SW * SH];
    let step_x = (w / 160).max(1);
    let step_y = (h / 90).max(1);
    let plot = |acc: &mut Vec<u32>, x: usize, y: usize, c: usize| {
        if x < SW && y < SH {
            acc[(y * SW + x) * 3 + c] += 1;
        }
    };
    match mode {
        ScopeMode::Histogram => {
            let mut bins = [[0u32; 256]; 3];
            for p in buf.chunks_exact(4).step_by(3) {
                for c in 0..3 {
                    bins[c][p[c] as usize] += 1;
                }
            }
            let mx = bins.iter().flat_map(|b| b.iter()).copied().max().unwrap_or(1).max(1) as f32;
            for x in 0..SW {
                for c in 0..3 {
                    let hh = ((bins[c][x] as f32 / mx).sqrt() * (SH as f32 - 4.0)) as usize;
                    for y in 0..hh.min(SH) {
                        let i = (SH - 1 - y) * SW + x;
                        let mut col = px[i].to_array();
                        col[c] = col[c].saturating_add(160);
                        px[i] = Color32::from_rgb(col[0], col[1], col[2]);
                    }
                }
            }
            return egui::ColorImage::new([SW, SH], px);
        }
        ScopeMode::Waveform => {
            for y in (0..h).step_by(step_y) {
                for x in (0..w).step_by(step_x) {
                    let p = &buf[(y * w + x) * 4..];
                    let l = (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32) as usize;
                    plot(&mut img, x * SW / w, SH - 1 - l * (SH - 1) / 255, 1);
                }
            }
        }
        ScopeMode::Parade => {
            for y in (0..h).step_by(step_y) {
                for x in (0..w).step_by(step_x) {
                    let p = &buf[(y * w + x) * 4..];
                    for c in 0..3 {
                        plot(&mut img, x * (SW / 3) / w + c * (SW / 3), SH - 1 - p[c] as usize * (SH - 1) / 255, c);
                    }
                }
            }
        }
        ScopeMode::Vectorscope => {
            for y in (0..h).step_by(step_y) {
                for x in (0..w).step_by(step_x) {
                    let p = &buf[(y * w + x) * 4..];
                    let (r, g, b) = (p[0] as f32, p[1] as f32, p[2] as f32);
                    let cb = -0.1146 * r - 0.3854 * g + 0.5 * b;
                    let cr = 0.5 * r - 0.4542 * g - 0.0458 * b;
                    let sx = (SW as f32 / 2.0 + cb / 128.0 * (SH as f32 / 2.0 - 4.0) * 1.4) as usize;
                    let sy = (SH as f32 / 2.0 - cr / 128.0 * (SH as f32 / 2.0 - 4.0) * 1.4) as usize;
                    plot(&mut img, sx + 0, sy, 1);
                    let i = (sy.min(SH - 1) * SW + sx.min(SW - 1)) * 3;
                    img[i] = img[i].max(1);
                }
            }
        }
    }
    let mx = (img.iter().copied().max().unwrap_or(1)).max(1) as f32;
    for i in 0..SW * SH {
        let g = img[i * 3 + 1] as f32;
        let (r0, b0) = (img[i * 3] as f32, img[i * 3 + 2] as f32);
        if mode == ScopeMode::Parade {
            let v = |n: f32| ((n / mx * 6.0).min(1.0) * 255.0) as u8;
            px[i] = Color32::from_rgb(v(r0).max(12), v(g).max(12), v(b0).max(12));
        } else if g > 0.0 || r0 > 0.0 {
            let v = ((g.max(r0) / mx * 8.0).min(1.0) * 255.0) as u8;
            px[i] = Color32::from_rgb(v / 3, v, v / 3);
        }
    }
    // graticule
    for k in 0..=4 {
        let y = k * (SH - 1) / 4;
        if mode != ScopeMode::Vectorscope {
            for x in 0..SW {
                if px[y * SW + x] == Color32::from_rgb(12, 12, 12) {
                    px[y * SW + x] = Color32::from_rgb(40, 40, 40);
                }
            }
        }
    }
    if mode == ScopeMode::Vectorscope {
        let (cx, cy, rr) = (SW as f32 / 2.0, SH as f32 / 2.0, SH as f32 / 2.0 - 6.0);
        for a in 0..360 {
            let (s, c) = (a as f32).to_radians().sin_cos();
            let (x, y) = ((cx + c * rr) as usize, (cy + s * rr) as usize);
            if x < SW && y < SH {
                px[y * SW + x] = Color32::from_rgb(70, 70, 70);
            }
        }
    }
    egui::ColorImage::new([SW, SH], px)
}

fn parse_times(s: &str, key: &str) -> Vec<f64> {
    s.lines().filter_map(|l| l.split(key).nth(1)).filter_map(|r| r.trim().split(|c: char| c.is_whitespace() || c == '|').next()?.parse().ok()).collect()
}

fn srt_time(t: f64) -> String {
    let ms = (t * 1000.0).round() as i64;
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

impl App {
    pub fn tools_menu(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.tools.scopes, "Scopes (waveform / vectorscope / parade / histogram)");
        ui.checkbox(&mut self.tools.history, "History panel");
        ui.checkbox(&mut self.tools.mixer, "Audio Track Mixer");
        ui.checkbox(&mut self.tools.markers, "Markers panel");
        ui.checkbox(&mut self.tools.captions, "Captions / Text-based editing");
        ui.checkbox(&mut self.tools.compare, "Comparison view (split before/after)");
        ui.separator();
        if ui.button("Detect silence in selected clip -> markers").clicked() {
            self.detect(true);
            ui.close();
        }
        if ui.button("Remove silence in selected clip (extract)").clicked() {
            self.remove_silence();
            ui.close();
        }
        if ui.button("Detect scene edits in selected clip -> markers").clicked() {
            self.detect(false);
            ui.close();
        }
        ui.separator();
        if ui.button("Add adjustment layer at playhead").clicked() {
            match self.project.add_graphics_clip(Comp::default(), "Adjustment Layer", self.playhead, 5.0) {
                Some(id) => {
                    if let Some(c) = self.project.clip_mut(id) {
                        c.x.adjustment = true;
                    }
                    self.sel_clip = Some(id);
                    self.status = "Adjustment layer added - grade it in the Lumetri tab or add effects".into();
                }
                None => self.status = "No free video track at the playhead".into(),
            }
            ui.close();
        }
    }

    fn sel_media_path(&self) -> Option<(Id, String)> {
        let id = self.sel_clip?;
        match &self.project.clip(id)?.kind {
            ClipKind::Media(m) => self.project.media(*m).filter(|m| matches!(m.kind, MediaKind::Video | MediaKind::Audio)).map(|m| (id, m.path.clone())),
            _ => None,
        }
    }

    fn detect(&mut self, silence: bool) {
        let Some((id, path)) = self.sel_media_path() else {
            self.status = "Select a video/audio clip first".into();
            return;
        };
        if !media::ffmpeg_available() {
            self.status = "ffmpeg is required for detection".into();
            return;
        }
        let (db, len) = (self.tools.sil_db, self.tools.sil_len);
        let tx = self.tx.clone();
        self.status = "Analyzing...".into();
        std::thread::spawn(move || {
            let mut cmd = media::tool("ffmpeg");
            if silence {
                cmd.args(["-hide_banner", "-nostats", "-i", &path, "-af", &format!("silencedetect=noise={db}dB:d={len}"), "-vn", "-f", "null", "-"]);
            } else {
                cmd.args(["-hide_banner", "-nostats", "-i", &path, "-vf", "select='gt(scene,0.35)',showinfo", "-an", "-f", "null", "-"]);
            }
            let out = cmd.output().map(|o| String::from_utf8_lossy(&o.stderr).to_string()).unwrap_or_default();
            let d = if silence {
                let s = parse_times(&out, "silence_start:");
                let e = parse_times(&out, "silence_end:");
                Detect::Silence(id, s.into_iter().zip(e).collect())
            } else {
                Detect::Scenes(id, parse_times(&out, "pts_time:"))
            };
            let _ = tx.send(Msg::Detected(d));
        });
    }

    pub fn on_detected(&mut self, d: Detect) {
        match d {
            Detect::Silence(id, ranges) => {
                let Some(c) = self.project.clip(id).cloned() else { return };
                let n = ranges.len();
                for (a, b) in &ranges {
                    for t in [*a, *b] {
                        let tl = c.start + (t - c.src_in) / c.x.speed;
                        if tl >= c.start && tl <= c.end() {
                            self.project.markers.push(tl);
                        }
                    }
                }
                self.silences = ranges.into_iter().map(|(a, b)| (id, a, b)).collect();
                self.status = format!("{n} silent range(s) found - markers added");
            }
            Detect::Scenes(id, times) => {
                let Some(c) = self.project.clip(id).cloned() else { return };
                let mut n = 0;
                for t in times {
                    let tl = c.start + (t - c.src_in) / c.x.speed;
                    if tl > c.start && tl < c.end() {
                        self.project.markers.push(tl);
                        n += 1;
                    }
                }
                self.status = format!("{n} scene edit(s) marked");
            }
        }
    }

    fn remove_silence(&mut self) {
        let Some((id, _)) = self.sel_media_path() else { return };
        let mut ranges: Vec<(f64, f64)> = self.silences.iter().filter(|s| s.0 == id).map(|s| (s.1, s.2)).collect();
        if ranges.is_empty() {
            self.status = "Run 'Detect silence' first".into();
            return;
        }
        let Some(c) = self.project.clip(id).cloned() else { return };
        ranges.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (a, b) in ranges {
            let (ta, tb) = (c.start + (a - c.src_in) / c.x.speed, c.start + (b - c.src_in) / c.x.speed);
            if tb > ta + 0.05 {
                self.project.in_pt = Some(ta.max(c.start));
                self.project.out_pt = Some(tb.min(c.end()));
                self.lift_extract(true);
            }
        }
        self.project.in_pt = None;
        self.project.out_pt = None;
        self.silences.clear();
        self.status = "Silence removed".into();
    }

    pub fn tool_windows(&mut self, ctx: &egui::Context, buf_info: (usize, usize)) {
        if self.tools.sil_len <= 0.0 {
            self.tools.sil_db = -35.0;
            self.tools.sil_len = 0.6;
            self.tools.scope_mode = Some(ScopeMode::Waveform);
        }
        if self.tools.scopes {
            let mut open = true;
            egui::Window::new("Scopes").open(&mut open).default_size([300.0, 230.0]).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (m, l) in [(ScopeMode::Waveform, "Waveform"), (ScopeMode::Parade, "RGB Parade"), (ScopeMode::Vectorscope, "Vectorscope"), (ScopeMode::Histogram, "Histogram")] {
                        if ui.selectable_label(self.tools.scope_mode == Some(m), l).clicked() {
                            self.tools.scope_mode = Some(m);
                        }
                    }
                });
                let mode = self.tools.scope_mode.unwrap_or(ScopeMode::Waveform);
                let img = scope_image(mode, &self.renderer.buf, buf_info.0, buf_info.1);
                match &mut self.tools.scope_tex {
                    Some(t) => t.set(img, egui::TextureOptions::NEAREST),
                    None => self.tools.scope_tex = Some(ctx.load_texture("scope", img, egui::TextureOptions::NEAREST)),
                }
                if let Some(t) = &self.tools.scope_tex {
                    ui.add(egui::Image::new(t).fit_to_exact_size(egui::vec2(ui.available_width().max(200.0), 170.0)));
                }
            });
            self.tools.scopes = open;
        }
        if self.tools.mixer {
            let mut open = true;
            egui::Window::new("Audio Track Mixer").open(&mut open).default_size([340.0, 220.0]).show(ctx, |ui| {
                ui.checkbox(&mut self.audio.enabled, "Audio playback");
                ui.add(egui::Slider::new(&mut self.audio.master, 0.0..=1.5).text("Master"));
                ui.separator();
                for tr in self.project.tracks.iter_mut().filter(|t| t.kind == TrackKind::Audio) {
                    ui.horizontal(|ui| {
                        ui.label(&tr.name);
                        if icon_button(ui, Icon::Speaker, tr.muted, 22.0, "Mute track").clicked() {
                            tr.muted = !tr.muted;
                        }
                        if icon_button(ui, Icon::Solo, tr.solo, 22.0, "Solo track").clicked() {
                            tr.solo = !tr.solo;
                        }
                        ui.add(egui::Slider::new(&mut tr.gain, 0.0..=2.0).text("Vol"));
                        ui.add(egui::Slider::new(&mut tr.pan, -1.0..=1.0).text("Pan"));
                    });
                }
                ui.label(egui::RichText::new("Changes apply on next play/export (rendered via FFmpeg).").color(TEXT_DIM).size(11.0));
            });
            self.tools.mixer = open;
        }
        if self.tools.history {
            let mut open = true;
            egui::Window::new("History").open(&mut open).default_size([240.0, 260.0]).show(ctx, |ui| {
                ui.label(egui::RichText::new(format!("{} undo step(s), {} redo", self.undo.len(), self.redo.len())).color(TEXT_DIM));
                let mut target = None;
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for i in (0..self.undo.len()).rev() {
                        if ui.selectable_label(false, format!("State {}", i + 1)).on_hover_text("Revert to this state").clicked() {
                            target = Some(i);
                        }
                    }
                    ui.label(egui::RichText::new("Current").color(ACCENT));
                });
                if let Some(i) = target {
                    while self.undo.len() > i {
                        self.do_undo();
                    }
                }
            });
            self.tools.history = open;
        }
        if self.tools.markers {
            let mut open = true;
            egui::Window::new("Markers").open(&mut open).default_size([240.0, 260.0]).show(ctx, |ui| {
                let fps = self.project.fps;
                let mut del = None;
                let mut jump = None;
                self.project.markers.sort_by(|a, b| a.total_cmp(b));
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (i, m) in self.project.markers.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.link(timecode(*m, fps)).clicked() {
                                jump = Some(*m);
                            }
                            if icon_button(ui, Icon::Trash, false, 20.0, "Delete marker").clicked() {
                                del = Some(i);
                            }
                        });
                    }
                });
                if let Some(t) = jump {
                    self.seek(t);
                }
                if let Some(i) = del {
                    self.project.markers.remove(i);
                }
            });
            self.tools.markers = open;
        }
        if self.tools.captions {
            let mut open = true;
            egui::Window::new("Captions").open(&mut open).default_size([380.0, 300.0]).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Add at playhead").clicked() {
                        let t = self.playhead;
                        self.project.captions.push((t, t + 2.0, "New caption".into()));
                    }
                    if ui.button("Import SRT…").clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("SRT", &["srt"]).pick_file() {
                            if let Ok(s) = std::fs::read_to_string(p) {
                                self.project.captions = parse_srt(&s);
                            }
                        }
                    }
                    if ui.button("Export SRT…").clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_file_name("captions.srt").save_file() {
                            let mut s = String::new();
                            for (i, (a, b, t)) in self.project.captions.iter().enumerate() {
                                s += &format!("{}\n{} --> {}\n{}\n\n", i + 1, srt_time(*a), srt_time(*b), t);
                            }
                            let _ = std::fs::write(p, s);
                        }
                    }
                });
                ui.label(egui::RichText::new("Caption list for SRT import/export and text editing. Not burned into the render; no automatic transcription.").color(TEXT_DIM).size(11.0));
                let mut del = None;
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (i, (a, b, t)) in self.project.captions.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(a).speed(0.05).suffix(" s"));
                            ui.add(egui::DragValue::new(b).speed(0.05).suffix(" s"));
                            ui.text_edit_singleline(t);
                            if icon_button(ui, Icon::Trash, false, 20.0, "Delete caption").clicked() {
                                del = Some(i);
                            }
                        });
                    }
                });
                if let Some(i) = del {
                    self.project.captions.remove(i);
                }
            });
            self.tools.captions = open;
        }
    }
}

pub fn parse_srt(s: &str) -> Vec<(f64, f64, String)> {
    let tc = |t: &str| -> Option<f64> {
        let t = t.trim().replace(',', ".");
        let p: Vec<&str> = t.split(':').collect();
        if p.len() != 3 {
            return None;
        }
        Some(p[0].parse::<f64>().ok()? * 3600.0 + p[1].parse::<f64>().ok()? * 60.0 + p[2].parse::<f64>().ok()?)
    };
    let mut out = Vec::new();
    for block in s.replace("\r\n", "\n").split("\n\n") {
        let lines: Vec<&str> = block.lines().filter(|l| !l.trim().is_empty()).collect();
        let Some(ti) = lines.iter().position(|l| l.contains("-->")) else { continue };
        let mut it = lines[ti].split("-->");
        if let (Some(a), Some(b)) = (it.next().and_then(tc), it.next().and_then(tc)) {
            out.push((a, b, lines[ti + 1..].join(" ")));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn srt_roundtrip() {
        let v = parse_srt("1\n00:00:01,500 --> 00:00:03,000\nHello\nworld\n\n2\n00:01:00,000 --> 00:01:01,250\nBye\n");
        assert_eq!(v.len(), 2);
        assert!((v[0].0 - 1.5).abs() < 1e-9 && v[0].2 == "Hello world");
        assert!((v[1].1 - 61.25).abs() < 1e-9);
        assert_eq!(srt_time(61.25), "00:01:01,250");
    }
    #[test]
    fn parses_ffmpeg_times() {
        let s = "[silencedetect @ x] silence_start: 1.25\n[silencedetect @ x] silence_end: 2.5 | silence_duration: 1.25\n";
        assert_eq!(parse_times(s, "silence_start:"), vec![1.25]);
        assert_eq!(parse_times(s, "silence_end:"), vec![2.5]);
    }
}
