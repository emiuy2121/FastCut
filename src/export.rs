use crate::app::App;
use crate::media::{self, ExportMedia};
use crate::model::*;
use crate::render::Renderer;
use crate::ui_kit::*;
use eframe::egui;
use std::io::Write;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct Progress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    pub cancel: AtomicBool,
    pub finished: AtomicBool,
    pub message: Mutex<String>,
}

pub struct ExportState {
    pub res: usize, // 0=1080p 1=720p 2=480p
    pub use_range: bool,
    pub crf: u32,
    pub out: Option<PathBuf>,
    pub progress: Option<Arc<Progress>>,
}

impl Default for ExportState {
    fn default() -> Self {
        Self { res: 0, use_range: false, crf: 18, out: None, progress: None }
    }
}

fn dims(res: usize) -> (usize, usize) {
    match res {
        0 => (1920, 1080),
        1 => (1280, 720),
        _ => (854, 480),
    }
}

struct Job {
    project: Project,
    w: usize,
    h: usize,
    t0: f64,
    t1: f64,
    crf: u32,
    out: PathBuf,
}

fn run_export(job: Job, prog: Arc<Progress>) -> Result<String, String> {
    let fps = job.project.fps;
    let frames = (((job.t1 - job.t0) * fps).ceil() as usize).max(1);
    prog.total.store(frames, Ordering::Relaxed);
    let font = egui::FontDefinitions::default().font_data.get("Ubuntu-Light").map(|d| (*d.font).as_ref().to_vec());
    let mut r = Renderer::new(font);
    r.resize(job.w, job.h);
    let mut media = ExportMedia::default();

    if media::ffmpeg_available() {
        let mut cmd = media::tool("ffmpeg");
        cmd.args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", job.w, job.h), "-r", &format!("{fps}"), "-i", "-"]);
        let mut filters = Vec::new();
        let mut n = 0;
        for tr in job.project.tracks.iter().filter(|t| t.kind == TrackKind::Audio && !t.muted) {
            for c in &tr.clips {
                let ClipKind::Media(mid) = &c.kind else { continue };
                let Some(m) = job.project.media(*mid) else { continue };
                if !matches!(m.kind, MediaKind::Video | MediaKind::Audio) {
                    continue;
                }
                let eff = c.start.max(job.t0);
                let end = c.end().min(job.t1);
                if end - eff <= 0.01 {
                    continue;
                }
                cmd.args(["-ss", &format!("{:.3}", c.src_in + eff - c.start), "-t", &format!("{:.3}", end - eff), "-i", &m.path]);
                n += 1;
                let ms = ((eff - job.t0) * 1000.0).round() as i64;
                filters.push(format!("[{n}:a]aresample=48000,aformat=channel_layouts=stereo,adelay={ms}|{ms},volume={}[a{n}]", c.volume));
            }
        }
        if n > 0 {
            let ins: String = (1..=n).map(|i| format!("[a{i}]")).collect();
            filters.push(format!("{ins}amix=inputs={n}:normalize=0:duration=longest,atrim=duration={:.3}[aout]", job.t1 - job.t0));
            cmd.args(["-filter_complex", &filters.join(";"), "-map", "0:v", "-map", "[aout]", "-c:a", "aac", "-b:a", "192k"]);
        }
        cmd.args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-preset", "medium", "-crf", &job.crf.to_string(), "-movflags", "+faststart"]);
        cmd.arg(&job.out).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| format!("ffmpeg failed to start: {e}"))?;
        let mut stdin = child.stdin.take().unwrap();
        let mut broken = false;
        for i in 0..frames {
            if prog.cancel.load(Ordering::Relaxed) {
                break;
            }
            r.render(&job.project, job.t0 + i as f64 / fps, &mut media);
            if stdin.write_all(&r.buf).is_err() {
                broken = true;
                break;
            }
            prog.done.store(i + 1, Ordering::Relaxed);
        }
        drop(stdin);
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if prog.cancel.load(Ordering::Relaxed) {
            let _ = std::fs::remove_file(&job.out);
            return Err("Cancelled".into());
        }
        if broken || !out.status.success() {
            return Err(format!("ffmpeg error: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("unknown")));
        }
        Ok(format!("Exported {}", job.out.display()))
    } else {
        let dir = job.out.with_extension("frames");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        for i in 0..frames {
            if prog.cancel.load(Ordering::Relaxed) {
                return Err("Cancelled".into());
            }
            r.render(&job.project, job.t0 + i as f64 / fps, &mut media);
            image::save_buffer(dir.join(format!("frame_{:05}.png", i + 1)), &r.buf, job.w as u32, job.h as u32, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
            prog.done.store(i + 1, Ordering::Relaxed);
        }
        Ok(format!("ffmpeg not found - wrote PNG sequence to {}", dir.display()))
    }
}

impl App {
    pub fn export_ui(&mut self, ui: &mut egui::Ui) {
        if let Some(p) = &self.export.progress {
            if p.finished.load(Ordering::Relaxed) {
                self.status = p.message.lock().unwrap().clone();
                self.export.progress = None;
            }
        }
        ui.vertical_centered(|ui| {
            ui.set_max_width(520.0);
            ui.add_space(30.0);
            ui.label(egui::RichText::new("Export").size(22.0));
            ui.add_space(10.0);
            let has_ff = media::ffmpeg_available();
            ui.label(egui::RichText::new(if has_ff { "Format: MP4 (H.264 + AAC) via ffmpeg" } else { "ffmpeg not found on PATH: exporting a PNG image sequence (no audio)" }).color(if has_ff { TEXT } else { egui::Color32::from_rgb(235, 180, 40) }));
            ui.add_space(8.0);
            egui::Grid::new("exp").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                ui.label("Resolution");
                egui::ComboBox::from_id_salt("res").selected_text(["1920x1080", "1280x720", "854x480"][self.export.res]).show_ui(ui, |ui| {
                    for (i, l) in ["1920x1080", "1280x720", "854x480"].iter().enumerate() {
                        ui.selectable_value(&mut self.export.res, i, *l);
                    }
                });
                ui.end_row();
                ui.label("Range");
                let has = self.project.in_pt.is_some() && self.project.out_pt.is_some();
                ui.add_enabled(has, egui::Checkbox::new(&mut self.export.use_range, "Work area (In to Out)"));
                ui.end_row();
                ui.label("Quality");
                ui.add(egui::Slider::new(&mut self.export.crf, 14..=30).text("CRF (lower = better)"));
                ui.end_row();
            });
            ui.add_space(12.0);
            ui.label(egui::RichText::new(self.export.out.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "No output file chosen".into())).color(TEXT_DIM));
            let running = self.export.progress.is_some();
            ui.horizontal(|ui| {
                ui.add_space(ui.available_width() / 2.0 - 120.0);
                if ui.add_enabled(!running, egui::Button::new("Choose file…")).clicked() {
                    let ext = if has_ff { "mp4" } else { "png" };
                    if let Some(p) = rfd::FileDialog::new().set_file_name(format!("{}.{ext}", self.project.name)).save_file() {
                        self.export.out = Some(p);
                    }
                }
                if ui.add_enabled(!running && self.export.out.is_some(), egui::Button::new(egui::RichText::new("Export").color(egui::Color32::WHITE)).fill(ACCENT)).clicked() {
                    self.start_export();
                }
            });
            if let Some(p) = self.export.progress.clone() {
                let (d, t) = (p.done.load(Ordering::Relaxed), p.total.load(Ordering::Relaxed).max(1));
                ui.add_space(10.0);
                ui.add(egui::ProgressBar::new(d as f32 / t as f32).text(format!("{d} / {t} frames")));
                if ui.button("Cancel").clicked() {
                    p.cancel.store(true, Ordering::Relaxed);
                }
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            } else {
                ui.add_space(10.0);
                ui.label(egui::RichText::new(&self.status).color(TEXT_DIM));
            }
        });
    }

    fn start_export(&mut self) {
        let Some(out) = self.export.out.clone() else { return };
        let (w, h) = dims(self.export.res);
        let end = self.seq_end();
        let (t0, t1) = match (self.export.use_range, self.project.in_pt, self.project.out_pt) {
            (true, Some(a), Some(b)) if b > a => (a, b.min(end)),
            _ => (0.0, end),
        };
        if t1 - t0 < 0.05 {
            self.status = "Nothing to export".into();
            return;
        }
        let job = Job { project: self.project.clone(), w, h, t0, t1, crf: self.export.crf, out };
        let prog = Arc::new(Progress::default());
        self.export.progress = Some(prog.clone());
        let ctx_prog = prog.clone();
        std::thread::spawn(move || {
            let msg = match run_export(job, ctx_prog.clone()) {
                Ok(m) | Err(m) => m,
            };
            *ctx_prog.message.lock().unwrap() = msg;
            ctx_prog.finished.store(true, Ordering::Relaxed);
        });
    }
}
