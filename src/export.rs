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
    pub fmt: usize,
    pub queue: Vec<Job>,
}

/// (label, extension, codec args, has audio)
pub const FORMATS: [(&str, &str, &[&str], bool); 8] = [
    ("H.264 MP4", "mp4", &["-c:v", "libx264", "-pix_fmt", "yuv420p", "-preset", "medium", "-movflags", "+faststart"], true),
    ("H.265 / HEVC MP4", "mp4", &["-c:v", "libx265", "-pix_fmt", "yuv420p", "-preset", "medium", "-tag:v", "hvc1"], true),
    ("ProRes 422 MOV", "mov", &["-c:v", "prores_ks", "-profile:v", "2", "-pix_fmt", "yuv422p10le"], true),
    ("DNxHR HQ MOV", "mov", &["-c:v", "dnxhd", "-profile:v", "dnxhr_hq", "-pix_fmt", "yuv422p"], true),
    ("VP9 WebM", "webm", &["-c:v", "libvpx-vp9", "-pix_fmt", "yuv420p", "-b:v", "0"], true),
    ("Animated GIF", "gif", &["-vf", "split[a][b];[a]palettegen[p];[b][p]paletteuse"], false),
    ("PNG sequence", "png", &[], false),
    ("Audio only (WAV)", "wav", &[], true),
];

impl Default for ExportState {
    fn default() -> Self {
        Self { res: 0, use_range: false, crf: 18, out: None, progress: None, fmt: 0, queue: Vec::new() }
    }
}

fn dims(res: usize) -> (usize, usize) {
    match res {
        0 => (1920, 1080),
        1 => (1280, 720),
        _ => (854, 480),
    }
}

pub struct Job {
    project: Project,
    w: usize,
    h: usize,
    t0: f64,
    t1: f64,
    crf: u32,
    out: PathBuf,
    fmt: usize,
}

/// ffmpeg audio filter chain for one clip (speed, EQ, dynamics, fades, pan...).
fn audio_chain(c: &Clip, tr: &Track, ms: i64, dur: f64) -> String {
    let a = &c.x.audio;
    let mut f = vec!["aresample=48000".to_string(), "aformat=channel_layouts=stereo".to_string()];
    let mut sp = c.x.speed;
    while sp > 2.0 {
        f.push("atempo=2.0".into());
        sp /= 2.0;
    }
    while sp < 0.5 {
        f.push("atempo=0.5".into());
        sp /= 0.5;
    }
    if (sp - 1.0).abs() > 1e-3 {
        f.push(format!("atempo={sp:.4}"));
    }
    if c.x.reverse {
        f.push("areverse".into());
    }
    if a.pitch.abs() > 0.01 {
        let r = 2f32.powf(a.pitch / 12.0);
        f.push(format!("asetrate=48000*{r:.5},aresample=48000,atempo={:.5}", 1.0 / r));
    }
    if a.denoise {
        f.push("afftdn=nr=12".into());
    }
    if a.highpass > 1.0 {
        f.push(format!("highpass=f={}", a.highpass));
    }
    if a.lowpass > 1.0 && a.lowpass < 19999.0 {
        f.push(format!("lowpass=f={}", a.lowpass));
    }
    if a.bass.abs() > 0.1 {
        f.push(format!("bass=g={}", a.bass));
    }
    if a.treble.abs() > 0.1 {
        f.push(format!("treble=g={}", a.treble));
    }
    if a.compress {
        f.push("acompressor=threshold=-18dB:ratio=3".into());
    }
    if a.echo > 0.01 {
        f.push(format!("aecho=0.8:0.8:{}:{:.2}", 250, a.echo * 0.6));
    }
    if a.reverb > 0.01 {
        f.push(format!("aecho=0.8:0.9:60|120|240:{:.2}|{:.2}|{:.2}", a.reverb * 0.5, a.reverb * 0.35, a.reverb * 0.2));
    }
    if a.pan.abs() > 0.01 {
        let (l, r) = ((1.0 - a.pan.max(0.0)).clamp(0.0, 1.0), (1.0 + a.pan.min(0.0)).clamp(0.0, 1.0));
        f.push(format!("pan=stereo|c0={l:.3}*c0|c1={r:.3}*c1"));
    }
    if a.fade_in > 0.0 {
        f.push(format!("afade=t=in:d={}", a.fade_in));
    }
    if a.fade_out > 0.0 {
        f.push(format!("afade=t=out:st={:.3}:d={}", (dur - a.fade_out as f64).max(0.0), a.fade_out));
    }
    f.push(format!("volume={}", c.volume * tr.gain));
    if tr.pan.abs() > 0.01 {
        let (l, r) = ((1.0 - tr.pan.max(0.0)).clamp(0.0, 1.0), (1.0 + tr.pan.min(0.0)).clamp(0.0, 1.0));
        f.push(format!("pan=stereo|c0={l:.3}*c0|c1={r:.3}*c1"));
    }
    if a.loudnorm {
        f.push("loudnorm=I=-16:TP=-1.5:LRA=11".into());
    }
    if a.limiter {
        f.push("alimiter=limit=0.95".into());
    }
    f.push(format!("adelay={ms}|{ms}"));
    f.join(",")
}

/// Builds ffmpeg audio inputs + filter graph for the range; output label is `[aout]`.
/// `base` is the index of the first audio input in the final command.
pub fn build_audio(project: &Project, t0: f64, t1: f64, base: usize) -> Option<(Vec<String>, String)> {
    let mut args: Vec<String> = Vec::new();
    let mut filters = Vec::new();
    let (mut n, mut normal, mut ducked) = (0usize, Vec::new(), Vec::new());
    let any_solo = project.tracks.iter().any(|t| t.kind == TrackKind::Audio && t.solo);
    for tr in project.tracks.iter().filter(|t| t.kind == TrackKind::Audio && !t.muted && (!any_solo || t.solo)) {
        for c in &tr.clips {
            let ClipKind::Media(mid) = &c.kind else { continue };
            let Some(m) = project.media(*mid) else { continue };
            if !matches!(m.kind, MediaKind::Video | MediaKind::Audio) || !m.has_audio {
                continue;
            }
            let eff = c.start.max(t0);
            let end = c.end().min(t1);
            if end - eff <= 0.01 {
                continue;
            }
            let sp = c.x.speed;
            args.extend(["-ss".into(), format!("{:.3}", c.src_in + (eff - c.start) * sp), "-t".into(), format!("{:.3}", (end - eff) * sp), "-i".into(), m.path.clone()]);
            n += 1;
            let ms = ((eff - t0) * 1000.0).round() as i64;
            filters.push(format!("[{}:a]{}[a{n}]", base + n - 1, audio_chain(c, tr, ms, end - eff)));
            if c.x.audio.duck { ducked.push(n) } else { normal.push(n) }
        }
    }
    if n == 0 {
        return None;
    }
    let dur = t1 - t0;
    let mix = |ids: &[usize], out: &str| {
        let ins: String = ids.iter().map(|i| format!("[a{i}]")).collect();
        format!("{ins}amix=inputs={}:normalize=0:duration=longest,atrim=duration={dur:.3}[{out}]", ids.len())
    };
    if !ducked.is_empty() && !normal.is_empty() {
        filters.push(mix(&normal, "dlg"));
        filters.push(mix(&ducked, "mus"));
        filters.push("[dlg]asplit[dlg1][dlg2]".into());
        filters.push("[mus][dlg2]sidechaincompress=threshold=0.03:ratio=8:attack=20:release=400[duckd]".into());
        filters.push("[dlg1][duckd]amix=inputs=2:normalize=0:duration=longest[aout]".into());
    } else {
        let all: Vec<usize> = (1..=n).collect();
        filters.push(mix(&all, "aout"));
    }
    Some((args, filters.join(";")))
}

fn run_export(job: Job, prog: Arc<Progress>) -> Result<String, String> {
    let fps = job.project.fps;
    let frames = (((job.t1 - job.t0) * fps).ceil() as usize).max(1);
    prog.total.store(frames, Ordering::Relaxed);
    let font = egui::FontDefinitions::default().font_data.get("Ubuntu-Light").map(|d| (*d.font).as_ref().to_vec());
    let mut r = Renderer::new(font);
    r.resize(job.w, job.h);
    let mut media = ExportMedia::default();

    let (_, ext, vargs, _) = FORMATS[job.fmt];
    if media::ffmpeg_available() && ext != "png" {
        let mut cmd = media::tool("ffmpeg");
        cmd.args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", job.w, job.h), "-r", &format!("{fps}"), "-i", "-"]);
        let mut have_audio = false;
        if let Some((args, graph)) = build_audio(&job.project, job.t0, job.t1, 1) {
            cmd.args(&args);
            have_audio = true;
            if ext == "wav" {
                cmd.args(["-filter_complex", &graph, "-map", "[aout]", "-c:a", "pcm_s16le"]);
            } else if FORMATS[job.fmt].3 {
                let ac = if ext == "webm" { "libopus" } else if ext == "mov" { "pcm_s16le" } else { "aac" };
                cmd.args(["-filter_complex", &graph, "-map", "0:v", "-map", "[aout]", "-c:a", ac]);
                if ac == "aac" {
                    cmd.args(["-b:a", "192k"]);
                }
            }
        }
        if ext == "wav" && !have_audio {
            return Err("No audio clips to export".into());
        }
        if ext != "wav" {
            cmd.args(vargs);
            if matches!(ext, "mp4" | "webm") {
                cmd.args(["-crf", &job.crf.to_string()]);
            }
        }        cmd.arg(&job.out).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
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
            if !has_ff {
                ui.label(egui::RichText::new("ffmpeg not found on PATH: only a PNG image sequence (no audio) can be exported").color(egui::Color32::from_rgb(235, 180, 40)));
                self.export.fmt = 6;
            }
            ui.add_space(8.0);
            egui::Grid::new("exp").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                ui.label("Format");
                egui::ComboBox::from_id_salt("fmt").selected_text(FORMATS[self.export.fmt].0).show_ui(ui, |ui| {
                    for (i, f) in FORMATS.iter().enumerate() {
                        ui.add_enabled_ui(has_ff || i == 6, |ui| ui.selectable_value(&mut self.export.fmt, i, f.0));
                    }
                });
                ui.end_row();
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
                    let ext = FORMATS[self.export.fmt].1;
                    if let Some(p) = rfd::FileDialog::new().set_file_name(format!("{}.{ext}", self.project.name)).save_file() {
                        self.export.out = Some(p);
                    }
                }
                if ui.add_enabled(!running && self.export.out.is_some(), egui::Button::new(egui::RichText::new("Export").color(egui::Color32::WHITE)).fill(ACCENT)).clicked() {
                    self.start_export(false);
                }
                if ui.add_enabled(self.export.out.is_some(), egui::Button::new("Add to queue")).clicked() {
                    self.start_export(true);
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(format!("Render queue: {} job(s)", self.export.queue.len()));
                if ui.add_enabled(!running && !self.export.queue.is_empty(), egui::Button::new("Start queue")).clicked() {
                    self.run_queue();
                }
                if ui.button("Export EDL…").on_hover_text("CMX3600 EDL of the video tracks").clicked() {
                    if let Some(p) = rfd::FileDialog::new().set_file_name(format!("{}.edl", self.project.name)).save_file() {
                        self.status = match std::fs::write(&p, self.make_edl()) { Ok(_) => format!("EDL written to {}", p.display()), Err(e) => e.to_string() };
                    }
                }
                if ui.button("Export XML…").on_hover_text("Simplified Final Cut-style XML").clicked() {
                    if let Some(p) = rfd::FileDialog::new().set_file_name(format!("{}.xml", self.project.name)).save_file() {
                        self.status = match std::fs::write(&p, self.make_xml()) { Ok(_) => format!("XML written to {}", p.display()), Err(e) => e.to_string() };
                    }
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

    fn make_edl(&self) -> String {
        let fps = self.project.fps;
        let mut s = format!("TITLE: {}
FCM: NON-DROP FRAME

", self.project.name);
        let mut n = 1;
        for tr in self.project.tracks.iter().filter(|t| t.kind == TrackKind::Video) {
            for c in &tr.clips {
                let reel = c.name.chars().filter(|ch| ch.is_alphanumeric()).take(8).collect::<String>().to_uppercase();
                let (si, so) = (c.src_in, c.src_in + c.duration * c.x.speed);
                s += &format!("{n:03}  {reel:<8} V     C        {} {} {} {}
* FROM CLIP NAME: {}

", timecode(si, fps), timecode(so, fps), timecode(c.start, fps), timecode(c.end(), fps), c.name);
                n += 1;
            }
        }
        s
    }

    fn make_xml(&self) -> String {
        let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let fps = self.project.fps;
        let mut s = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<xmeml version=\"4\"><sequence><name>{}</name><rate><timebase>{}</timebase></rate><media>
", esc(&self.project.name), fps.round());
        for (kind, tag) in [(TrackKind::Video, "video"), (TrackKind::Audio, "audio")] {
            s += &format!("<{tag}>");
            for tr in self.project.tracks.iter().filter(|t| t.kind == kind) {
                s += "<track>";
                for c in &tr.clips {
                    let path = match &c.kind { ClipKind::Media(m) => self.project.media(*m).map(|m| m.path.clone()).unwrap_or_default(), _ => String::new() };
                    s += &format!("<clipitem><name>{}</name><start>{}</start><end>{}</end><in>{}</in><out>{}</out><file><pathurl>{}</pathurl></file></clipitem>
", esc(&c.name), (c.start * fps).round(), (c.end() * fps).round(), (c.src_in * fps).round(), ((c.src_in + c.duration * c.x.speed) * fps).round(), esc(&path));
                }
                s += "</track>";
            }
            s += &format!("</{tag}>");
        }
        s + "</media></sequence></xmeml>
"
    }

    fn make_job(&self) -> Option<Job> {
        let out = self.export.out.clone()?;
        let (mut w, mut h) = dims(self.export.res);
        if self.export.fmt == 7 {
            (w, h) = (16, 16);
        }
        let end = self.seq_end();
        let (t0, t1) = match (self.export.use_range, self.project.in_pt, self.project.out_pt) {
            (true, Some(a), Some(b)) if b > a => (a, b.min(end)),
            _ => (0.0, end),
        };
        if t1 - t0 < 0.05 {
            return None;
        }
        Some(Job { project: self.project.clone(), w, h, t0, t1, crf: self.export.crf, out, fmt: self.export.fmt })
    }

    fn run_queue(&mut self) {
        let jobs = std::mem::take(&mut self.export.queue);
        let prog = Arc::new(Progress::default());
        self.export.progress = Some(prog.clone());
        std::thread::spawn(move || {
            let mut msgs = Vec::new();
            for j in jobs {
                prog.done.store(0, Ordering::Relaxed);
                msgs.push(match run_export(j, prog.clone()) { Ok(m) | Err(m) => m });
            }
            *prog.message.lock().unwrap() = msgs.join(" | ");
            prog.finished.store(true, Ordering::Relaxed);
        });
    }

    fn start_export(&mut self, queue: bool) {
        let Some(job) = self.make_job() else { self.status = "Nothing to export (choose a file first)".into(); return };
        if queue {
            self.export.queue.push(job);
            self.status = "Added to render queue".into();
            return;
        }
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
