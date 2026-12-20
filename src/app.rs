use crate::export::ExportState;
use crate::media::{self, Frame, PreviewMedia};
use crate::model::*;
use crate::render::Renderer;
use crate::ui_kit::*;
use eframe::egui::{self, Key, Modifiers};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Workspace {
    Import,
    Edit,
    Color,
    Graphics,
    Export,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RightTab {
    Controls,
    Lumetri,
    Essential,
    Text,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    TrackFwd,
    TrackBwd,
    Ripple,
    Rolling,
    RateStretch,
    Razor,
    Slip,
    Slide,
    Pen,
    Rect,
    Ellipse,
    Hand,
    Zoom,
    Type,
}

impl Tool {
    pub const PALETTE: [(Tool, &'static str, &'static str); 15] = [
        (Tool::Select, "V", "Selection (V)"),
        (Tool::TrackFwd, "A>", "Track Select Forward (A) - Shift selects all tracks"),
        (Tool::TrackBwd, "<A", "Track Select Backward (Shift+A)"),
        (Tool::Ripple, "B", "Ripple Edit (B) - drag a clip edge, later clips follow"),
        (Tool::Rolling, "N", "Rolling Edit (N) - move the cut between two clips"),
        (Tool::RateStretch, "R", "Rate Stretch (R) - drag an edge to change clip speed"),
        (Tool::Razor, "C", "Razor (C) - click to cut, Shift cuts all tracks"),
        (Tool::Slip, "Y", "Slip (Y) - change source in/out inside the clip"),
        (Tool::Slide, "U", "Slide (U) - move clip, neighbours adjust"),
        (Tool::Pen, "P", "Pen (P) - draws in the Graphics workspace"),
        (Tool::Rect, "[]", "Rectangle - adds a rectangle graphic at the playhead"),
        (Tool::Ellipse, "()", "Ellipse - adds an ellipse graphic at the playhead"),
        (Tool::Hand, "H", "Hand (H) - drag to scroll the timeline"),
        (Tool::Zoom, "Z", "Zoom (Z) - click zoom in, Alt+click zoom out"),
        (Tool::Type, "T", "Type (T) - adds a title at the playhead"),
    ];
}

pub enum Msg {
    Imported(MediaItem, Option<Arc<Frame>>),
    ImportError(String),
    Thumb(Id, Option<Arc<Frame>>),
    Detected(crate::tools::Detect),
    AudioReady(u64, f64, Result<Option<Vec<u8>>, String>),
}

pub struct App {
    pub project: Project,
    pub committed: Project,
    pub undo: Vec<Project>,
    pub redo: Vec<Project>,
    pub path: Option<PathBuf>,

    pub playhead: f64,
    pub playing: bool,
    pub speed: f64,
    pub last_tick: std::time::Instant,
    pub workspace: Workspace,
    pub right_tab: RightTab,
    pub tool: Tool,
    pub snap: bool,

    pub sel_clip: Option<Id>,
    pub sel_layer: Option<Id>,
    pub sel_key: Option<(Id, usize, usize)>,
    pub sel_media: Option<Id>,
    pub source_tab: bool,

    pub pps: f64,
    pub scroll: f64,
    pub tl_drag: Option<crate::timeline::Drag>,

    pub gfx_pps: f64,
    pub gfx_scroll: f64,

    pub renderer: Renderer,
    pub media: PreviewMedia,
    pub tex: Option<egui::TextureHandle>,
    pub source_tex: Option<egui::TextureHandle>,
    pub source_rendered: Option<(Id, i64, u64)>,
    pub preview_zoom: u8,
    pub float_project: bool,
    pub float_inspector: bool,
    pub float_timeline: bool,
    pub rendered: Option<(Project, f64, usize, u64)>,
    pub preview_div: usize,

    pub thumbs: HashMap<Id, egui::TextureHandle>,
    pub thumb_requested: HashSet<Id>,
    pub tx: Sender<Msg>,
    pub rx: Receiver<Msg>,
    pub search: String,
    pub closed_bins: HashSet<String>,

    pub curve_channel: usize,
    pub export: ExportState,
    pub status: String,
    pub meter: f32,
    pub ctx_clip: Option<Id>,
    pub gfx_drag: Option<(Id, usize, f32)>,
    pub clipboard: Vec<crate::edit_ops::ClipEntry>,
    pub track_h: u8,
    pub tools: crate::tools::ToolsState,
    pub silences: Vec<(Id, f64, f64)>,
    pub audio: crate::audio::Audio,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_theme(&cc.egui_ctx);
        let font = egui::FontDefinitions::default()
            .font_data
            .get("Ubuntu-Light")
            .map(|d| (*d.font).as_ref().to_vec());
        let (tx, rx) = channel();
        let project = Project::sample();
        Self {
            committed: project.clone(),
            project,
            undo: Vec::new(),
            redo: Vec::new(),
            path: None,
            playhead: 0.0,
            playing: false,
            speed: 1.0,
            last_tick: std::time::Instant::now(),
            workspace: Workspace::Edit,
            right_tab: RightTab::Controls,
            tool: Tool::Select,
            snap: true,
            sel_clip: None,
            sel_layer: None,
            sel_key: None,
            sel_media: None,
            source_tab: false,
            pps: 90.0,
            scroll: 0.0,
            tl_drag: None,
            gfx_pps: 110.0,
            gfx_scroll: 0.0,
            renderer: Renderer::new(font),
            media: PreviewMedia::new(cc.egui_ctx.clone()),
            tex: None,
            source_tex: None,
            source_rendered: None,
            preview_zoom: 0,
            float_project: false,
            float_inspector: false,
            float_timeline: false,
            rendered: None,
            preview_div: 1,
            thumbs: HashMap::new(),
            thumb_requested: HashSet::new(),
            tx,
            rx,
            search: String::new(),
            closed_bins: HashSet::new(),
            curve_channel: 0,
            export: ExportState::default(),
            status: String::from("Ready"),
            meter: 0.0,
            ctx_clip: None,
            gfx_drag: None,
            clipboard: Vec::new(),
            track_h: 1,
            tools: Default::default(),
            silences: Vec::new(),
            audio: Default::default(),
        }
    }

    // ---------- history ----------
    pub fn commit_now(&mut self) {
        if self.project != self.committed {
            let old = std::mem::replace(&mut self.committed, self.project.clone());
            self.undo.push(old);
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    pub fn do_undo(&mut self) {
        self.commit_now();
        if let Some(p) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.project, p.clone()));
            self.committed = p;
            self.status = "Undo".into();
        }
    }

    pub fn do_redo(&mut self) {
        self.commit_now();
        if let Some(p) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.project, p.clone()));
            self.committed = p;
            self.status = "Redo".into();
        }
    }

    pub fn load_project(&mut self, p: Project, path: Option<PathBuf>) {
        self.project = p.clone();
        self.committed = p;
        self.undo.clear();
        self.redo.clear();
        self.path = path;
        self.sel_clip = None;
        self.sel_layer = None;
        self.sel_key = None;
        self.sel_media = None;
        self.playhead = 0.0;
        self.thumbs.clear();
        self.thumb_requested.clear();
        self.media.reset_stills();
        self.rendered = None;
    }

    pub fn new_project(&mut self) {
        let mut p = Project::empty();
        p.name = "Untitled".into();
        self.load_project(p, None);
    }

    pub fn save(&mut self, as_new: bool) {
        let path = if as_new || self.path.is_none() {
            rfd::FileDialog::new().add_filter("FastCut project", &["fcproj"]).set_file_name("project.fcproj").save_file()
        } else {
            self.path.clone()
        };
        if let Some(path) = path {
            self.project.name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            match self.project.save(&path) {
                Ok(()) => {
                    self.status = format!("Saved {}", path.display());
                    self.path = Some(path);
                }
                Err(e) => self.status = format!("Save failed: {e}"),
            }
        }
    }

    pub fn open(&mut self) {
        if let Some(path) = rfd::FileDialog::new().add_filter("FastCut project", &["fcproj"]).pick_file() {
            match Project::load(&path) {
                Ok(p) => {
                    self.status = format!("Opened {}", path.display());
                    self.load_project(p, Some(path));
                }
                Err(e) => self.status = format!("Open failed: {e}"),
            }
        }
    }

    // ---------- import / thumbnails ----------
    pub fn import_dialog(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter("Media", &["mp4", "mov", "mkv", "avi", "webm", "m4v", "wmv", "png", "jpg", "jpeg", "bmp", "gif", "webp", "mp3", "wav", "flac", "aac", "ogg", "m4a"])
            .pick_files()
        {
            self.start_import(files);
        }
    }

    pub fn start_import(&mut self, files: Vec<PathBuf>) {
        let tx = self.tx.clone();
        self.status = format!("Importing {} file(s)…", files.len());
        std::thread::spawn(move || {
            for f in files {
                let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let path = f.to_string_lossy().to_string();
                let mut item = MediaItem {
                    id: 0,
                    name,
                    path: path.clone(),
                    kind: MediaKind::Image,
                    duration: 5.0,
                    width: 1920,
                    height: 1080,
                    has_audio: false,
                    bin: "Media".into(),
                };
                let mut thumb = None;
                match ext.as_str() {
                    "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp" => {
                        if let Ok(d) = image::image_dimensions(&f) {
                            item.width = d.0;
                            item.height = d.1;
                        }
                        thumb = media::load_image_fit(&path, 96, 54).map(Arc::new);
                    }
                    "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" => {
                        item.kind = MediaKind::Audio;
                        item.has_audio = true;
                        let Some(probe) = media::probe(&path).filter(|p| p.has_audio && p.duration > 0.0) else {
                            let _ = tx.send(Msg::ImportError(format!("Cannot import {}: verify the file and install FFprobe.", item.name)));
                            continue;
                        };
                        item.duration = probe.duration;
                    }
                    _ => {
                        item.kind = MediaKind::Video;
                        match media::probe(&path) {
                            Some(p) if p.has_video && p.width > 0 && p.height > 0 && p.duration > 0.0 => {
                                item.width = p.width.max(2);
                                item.height = p.height.max(2);
                                item.duration = if p.duration > 0.0 { p.duration } else { 10.0 };
                                item.has_audio = p.has_audio;
                            }
                            _ => {
                                let _ = tx.send(Msg::ImportError(format!("Cannot import {}: verify the video and install FFprobe.", item.name)));
                                continue;
                            }
                        }
                        thumb = media::video_thumb(&path, item.width, item.height, 96, 54);
                    }
                }
                let _ = tx.send(Msg::Imported(item, thumb));
            }
        });
    }

    fn upload_thumb(&mut self, ctx: &egui::Context, id: Id, f: &Frame) {
        let img = egui::ColorImage::from_rgba_unmultiplied([f.w, f.h], &f.rgba);
        self.thumbs.insert(id, ctx.load_texture(format!("thumb{id}"), img, egui::TextureOptions::LINEAR));
    }

    fn poll_messages(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::ImportError(error) => self.status = error,
                Msg::Imported(mut item, thumb) => {
                    item.id = self.project.new_id();
                    let id = item.id;
                    self.status = format!("Imported {}", item.name);
                    self.project.media.push(item);
                    self.thumb_requested.insert(id);
                    if let Some(t) = thumb {
                        self.upload_thumb(ctx, id, &t);
                    }
                }
                Msg::Detected(d) => self.on_detected(d),
                Msg::AudioReady(g, t0, p) => self.on_audio_ready(g, t0, p),
                Msg::Thumb(id, f) => {
                    if let Some(f) = f {
                        self.upload_thumb(ctx, id, &f);
                    }
                }
            }
        }
        // thumbnails for generated items and projects loaded from disk
        let missing: Vec<MediaItem> = self
            .project
            .media
            .iter()
            .filter(|m| !self.thumb_requested.contains(&m.id))
            .cloned()
            .collect();
        for m in missing {
            self.thumb_requested.insert(m.id);
            match &m.kind {
                MediaKind::Bars => self.upload_thumb(ctx, m.id, &media::bars_frame(96, 54)),
                MediaKind::Matte(c) => self.upload_thumb(ctx, m.id, &media::matte_frame(96, 54, *c)),
                MediaKind::Audio => {}
                kind => {
                    let tx = self.tx.clone();
                    let is_video = *kind == MediaKind::Video;
                    std::thread::spawn(move || {
                        let f = if is_video {
                            media::video_thumb(&m.path, m.width, m.height, 96, 54)
                        } else {
                            media::load_image_fit(&m.path, 96, 54).map(Arc::new)
                        };
                        let _ = tx.send(Msg::Thumb(m.id, f));
                    });
                }
            }
        }
    }

    // ---------- timeline editing helpers ----------
    pub fn seq_end(&self) -> f64 {
        self.project.end_time()
    }

    pub fn frame_dur(&self) -> f64 {
        1.0 / self.project.fps
    }

    pub fn split_at_playhead(&mut self) {
        let t = self.playhead;
        let target = self.sel_clip.filter(|id| self.project.clip(*id).map(|c| t > c.start && t < c.end()).unwrap_or(false));
        let ids: Vec<Id> = match target {
            Some(id) => vec![id],
            None => self
                .project
                .tracks
                .iter()
                .filter(|tr| !tr.locked)
                .filter_map(|tr| tr.clips.iter().find(|c| t > c.start && t < c.end()))
                .map(|c| c.id)
                .collect(),
        };
        let mut done = HashSet::new();
        for id in ids {
            if done.contains(&id) || self.project.clip(id).is_none() {
                continue;
            }
            for g in self.project.group_ids(id) {
                done.insert(g);
            }
            self.project.split(id, t);
        }
    }

    pub fn delete_selected(&mut self, ripple: bool) {
        if let Some(id) = self.sel_clip {
            let ids = self.project.group_ids(id);
            self.project.delete_clips(&ids, ripple);
            self.sel_clip = None;
        }
    }

    pub fn add_media_at_playhead(&mut self, id: Id) {
        match self.project.place_media(id, self.playhead, None) {
            Some(c) => self.sel_clip = Some(c),
            None => self.status = "No free track at the playhead".into(),
        }
    }

    pub fn toggle_play(&mut self) {
        if self.playing {
            self.playing = false;
        } else {
            if self.playhead >= self.seq_end() - 1e-3 {
                self.playhead = 0.0;
            }
            self.speed = 1.0;
            self.playing = true;
        }
    }

    pub fn seek(&mut self, t: f64) {
        self.playhead = t.clamp(0.0, 3600.0 * 10.0);
        self.audio.stop();
    }

    pub fn zoom_fit(&mut self, width: f32) {
        let end = self.seq_end().max(5.0);
        self.pps = ((width as f64 - 40.0) / end).clamp(8.0, 600.0);
        self.scroll = 0.0;
    }

    // ---------- shortcuts ----------
    fn handle_keys(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        let (cmd, shift) = (Modifiers::COMMAND, Modifiers::SHIFT);
        let mut k = |m: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(m, key));
        if k(cmd | shift, Key::Z) || k(cmd, Key::Y) {
            self.do_redo();
        }
        if k(cmd, Key::Z) {
            self.do_undo();
        }
        if k(cmd, Key::S) {
            self.save(false);
        }
        if k(cmd | shift, Key::S) {
            self.save(true);
        }
        if k(cmd, Key::O) {
            self.open();
        }
        if k(cmd, Key::I) {
            self.import_dialog();
        }
        if k(cmd, Key::E) {
            self.workspace = Workspace::Export;
        }
        if k(cmd, Key::K) {
            self.split_at_playhead();
        }
        if k(cmd | shift, Key::K) {
            self.add_edit_all();
        }
        if !typing && k(cmd, Key::C) {
            self.copy_selection(false);
        }
        if !typing && k(cmd, Key::X) {
            self.copy_selection(true);
        }
        if k(cmd | shift, Key::V) {
            self.paste_attributes();
        }
        if k(cmd | Modifiers::ALT, Key::V) {
            self.paste_attributes();
        }
        if !typing && k(cmd, Key::V) {
            self.paste(false);
        }
        if k(cmd | Modifiers::ALT, Key::Backspace) {
            self.remove_attributes();
        }
        if typing {
            return;
        }
        if k(shift, Key::V) {
            self.paste(true);
        }
        if k(Modifiers::NONE, Key::Comma) {
            self.insert_overwrite(true);
        }
        if k(Modifiers::NONE, Key::Period) {
            self.insert_overwrite(false);
        }
        if k(Modifiers::NONE, Key::Semicolon) {
            self.lift_extract(false);
        }
        if k(Modifiers::NONE, Key::Quote) {
            self.lift_extract(true);
        }
        if k(Modifiers::NONE, Key::E) {
            self.extend_edit();
        }
        if k(Modifiers::NONE, Key::S) {
            self.snap = !self.snap;
        }
        for (key, tool) in [(Key::A, Tool::TrackFwd), (Key::B, Tool::Ripple), (Key::N, Tool::Rolling), (Key::R, Tool::RateStretch), (Key::Y, Tool::Slip), (Key::U, Tool::Slide), (Key::P, Tool::Pen), (Key::H, Tool::Hand), (Key::Z, Tool::Zoom), (Key::T, Tool::Type)] {
            if k(Modifiers::NONE, key) {
                self.set_tool(tool);
            }
        }
        if k(shift, Key::A) {
            self.tool = Tool::TrackBwd;
        }
        if k(Modifiers::NONE, Key::Space) {
            self.toggle_play();
        }
        if k(Modifiers::NONE, Key::K) {
            self.playing = false;
        }
        if k(Modifiers::NONE, Key::L) {
            self.speed = if self.playing && self.speed > 0.0 { (self.speed * 2.0).min(8.0) } else { 1.0 };
            self.playing = true;
        }
        if k(Modifiers::NONE, Key::J) {
            self.speed = if self.playing && self.speed < 0.0 { (self.speed * 2.0).max(-8.0) } else { -1.0 };
            self.playing = true;
        }
        let fd = self.frame_dur();
        if k(Modifiers::NONE, Key::ArrowLeft) {
            self.playing = false;
            self.seek(self.playhead - fd);
        }
        if k(Modifiers::NONE, Key::ArrowRight) {
            self.playing = false;
            self.seek(self.playhead + fd);
        }
        if k(Modifiers::SHIFT, Key::ArrowLeft) {
            self.seek(self.playhead - fd * 5.0);
        }
        if k(Modifiers::SHIFT, Key::ArrowRight) {
            self.seek(self.playhead + fd * 5.0);
        }
        if k(Modifiers::NONE, Key::Home) {
            self.seek(0.0);
        }
        if k(Modifiers::NONE, Key::End) {
            self.seek(self.seq_end());
        }
        if k(Modifiers::NONE, Key::I) {
            self.project.in_pt = Some(self.playhead);
        }
        if k(Modifiers::NONE, Key::O) {
            self.project.out_pt = Some(self.playhead);
        }
        if k(Modifiers::NONE, Key::M) {
            self.project.markers.push(self.playhead);
        }
        if k(Modifiers::NONE, Key::V) {
            self.tool = Tool::Select;
        }
        if k(Modifiers::NONE, Key::C) {
            self.tool = Tool::Razor;
        }
        if k(Modifiers::NONE, Key::Delete) || k(Modifiers::NONE, Key::Backspace) {
            self.delete_selected(false);
        }
        if k(Modifiers::SHIFT, Key::Delete) {
            self.delete_selected(true);
        }
        if k(Modifiers::NONE, Key::Equals) || k(Modifiers::NONE, Key::Plus) {
            self.pps = (self.pps * 1.25).min(800.0);
        }
        if k(Modifiers::NONE, Key::Minus) {
            self.pps = (self.pps / 1.25).max(6.0);
        }
        if k(Modifiers::NONE, Key::Backslash) {
            self.zoom_fit(900.0);
        }
    }

    // ---------- per-frame ----------
    fn tick(&mut self, ctx: &egui::Context) {
        let now = std::time::Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64();
        self.last_tick = now;
        self.poll_messages(ctx);
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            let p = f.path();
            if !p.as_os_str().is_empty() {
                self.start_import(vec![p.to_path_buf()]);
            }
        }
        self.handle_keys(ctx);
        if self.playing {
            self.playhead += dt * self.speed;
            let end = self.seq_end();
            if self.speed > 0.0 && self.playhead >= end {
                self.playhead = end;
                self.playing = false;
            } else if self.speed < 0.0 && self.playhead <= 0.0 {
                self.playhead = 0.0;
                self.playing = false;
            }
            ctx.request_repaint();
        }
        self.audio_sync();
        self.update_preview(ctx);
    }

    fn update_preview(&mut self, ctx: &egui::Context) {
        let div = self.preview_div.max(1);
        let source_size = self.project.tracks.iter().enumerate()
            .filter(|(_, track)| track.kind == TrackKind::Video && !track.muted)
            .filter_map(|(i, _)| self.project.clip_at(i, self.playhead))
            .filter_map(|clip| match clip.kind {
                ClipKind::Media(id) => self.project.media(id),
                _ => None,
            })
            .map(|media| (media.width as usize, media.height as usize))
            .max_by_key(|(w, h)| w.saturating_mul(*h))
            .unwrap_or((1920, 1080));
        // The sequence uses a 16:9 canvas; retain enough pixels for its largest active source.
        let width = source_size.0.max((source_size.1 * 16).div_ceil(9)).max(1920);
        let (w, h) = ((width / div).max(16) & !1, ((width * 9 / 16) / div).max(16) & !1);
        let rev = self.media.revision();
        let stale = match &self.rendered {
            None => true,
            Some((p, t, d, r)) => *d != div || *r != rev || (*t - self.playhead).abs() > 1e-6 || *p != self.project,
        };
        if !stale && !self.media.pending {
            return;
        }
        self.media.pending = false;
        self.media.error = None;
        self.renderer.resize(w, h);
        self.renderer.render(&self.project, self.playhead, &mut self.media);
        let img = egui::ColorImage::from_rgba_premultiplied([w, h], &self.renderer.buf);
        match &mut self.tex {
            Some(t) => t.set(img, egui::TextureOptions::LINEAR),
            None => self.tex = Some(ctx.load_texture("program", img, egui::TextureOptions::LINEAR)),
        }
        let keep = match &self.rendered {
            Some((p, ..)) if *p == self.project => None,
            _ => Some(self.project.clone()),
        };
        match (keep, &mut self.rendered) {
            (Some(p), slot) => *slot = Some((p, self.playhead, div, rev)),
            (None, Some(r)) => {
                r.1 = self.playhead;
                r.2 = div;
                r.3 = rev;
            }
            _ => {}
        }
        if self.media.pending {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
        // simple level meter driven by audio clips under the playhead
        let mut lvl = 0.0f32;
        if self.playing {
            for (ti, tr) in self.project.tracks.iter().enumerate() {
                if tr.kind == TrackKind::Audio && !tr.muted {
                    if let Some(c) = self.project.clip_at(ti, self.playhead) {
                        lvl = lvl.max(crate::timeline::pseudo_wave(c.id, self.playhead) * c.volume);
                    }
                }
            }
        }
        self.meter = self.meter * 0.7 + lvl * 0.3;
    }

    fn end_frame(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.pointer.any_down()) {
            self.commit_now();
        }
        if let Some(id) = self.sel_clip {
            if self.project.clip(id).is_none() {
                self.sel_clip = None;
            }
        }
    }

    pub fn target_media_clip(&self) -> Option<Id> {
        if let Some(c) = self.sel_clip.and_then(|id| self.project.clip(id)) {
            if c.x.adjustment {
                return Some(c.id);
            }
        }
        let ok = |id: Id| matches!(self.project.clip(id).map(|c| &c.kind), Some(ClipKind::Media(_)));
        if let Some(id) = self.sel_clip.filter(|id| ok(*id)) {
            let c = self.project.clip(id)?;
            if let ClipKind::Media(m) = &c.kind {
                if self.project.media(*m).map(|m| m.kind.is_visual()).unwrap_or(false) {
                    return Some(id);
                }
            }
        }
        self.project.topmost_clip_at(self.playhead).filter(|c| ok(c.id)).map(|c| c.id)
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New Project").clicked() {
                    self.new_project();
                    ui.close();
                }
                if ui.button("Open…   Ctrl+O").clicked() {
                    self.open();
                    ui.close();
                }
                if ui.button("Save   Ctrl+S").clicked() {
                    self.save(false);
                    ui.close();
                }
                if ui.button("Save As…   Ctrl+Shift+S").clicked() {
                    self.save(true);
                    ui.close();
                }
                ui.separator();
                if ui.button("Import Media…   Ctrl+I").clicked() {
                    self.import_dialog();
                    ui.close();
                }
                if ui.button("Export…   Ctrl+E").clicked() {
                    self.workspace = Workspace::Export;
                    ui.close();
                }
                ui.separator();
                if ui.button("Exit").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui.add_enabled(!self.undo.is_empty(), egui::Button::new("Undo   Ctrl+Z")).clicked() {
                    self.do_undo();
                    ui.close();
                }
                if ui.add_enabled(!self.redo.is_empty(), egui::Button::new("Redo   Ctrl+Y")).clicked() {
                    self.do_redo();
                    ui.close();
                }
                ui.separator();
                if ui.button("Add Edit at Playhead   Ctrl+K").clicked() {
                    self.split_at_playhead();
                    ui.close();
                }
                if ui.button("Delete   Del").clicked() {
                    self.delete_selected(false);
                    ui.close();
                }
                if ui.button("Ripple Delete   Shift+Del").clicked() {
                    self.delete_selected(true);
                    ui.close();
                }
            });
            ui.menu_button("Graphics", |ui| {
                for (label, kind) in crate::graphics::new_layer_kinds() {
                    if ui.button(label).clicked() {
                        self.add_layer(kind, label);
                        ui.close();
                    }
                }
            });
            ui.menu_button("Tools", |ui| self.tools_menu(ui));
            ui.menu_button("View", |ui| {
                ui.checkbox(&mut self.snap, "Snapping");
                ui.separator();
                ui.checkbox(&mut self.float_project, "Float Project panel");
                ui.checkbox(&mut self.float_inspector, "Float Inspector panel");
                ui.checkbox(&mut self.float_timeline, "Float Timeline panel");
                if ui.button("Dock all panels").clicked() {
                    self.float_project = false;
                    self.float_inspector = false;
                    self.float_timeline = false;
                    ui.close();
                }
                ui.separator();
                ui.menu_button("Preview Resolution", |ui| {
                    for (d, l) in [(1, "Full"), (2, "1/2"), (4, "1/4")] {
                        if ui.selectable_label(self.preview_div == d, l).clicked() {
                            self.preview_div = d;
                            ui.close();
                        }
                    }
                });
            });
        });
    }

    fn tab_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            ui.add_space(8.0);
            let tabs = [
                (Workspace::Import, "Import"),
                (Workspace::Edit, "Edit"),
                (Workspace::Color, "Color"),
                (Workspace::Graphics, "Graphics"),
                (Workspace::Export, "Export"),
            ];
            for (w, label) in tabs {
                let sel = self.workspace == w;
                let r = ui.add(egui::Button::new(egui::RichText::new(label).size(14.0).color(if sel { egui::Color32::WHITE } else { TEXT_DIM })).frame(false));
                if sel {
                    let y = r.rect.bottom() + 2.0;
                    ui.painter().line_segment([egui::pos2(r.rect.left(), y), egui::pos2(r.rect.right(), y)], egui::Stroke::new(2.0, ACCENT));
                }
                if r.clicked() {
                    self.workspace = w;
                    if w == Workspace::Color {
                        self.right_tab = RightTab::Lumetri;
                    } else if w == Workspace::Edit && self.right_tab == RightTab::Lumetri {
                        self.right_tab = RightTab::Controls;
                    }
                }
                ui.add_space(10.0);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new(egui::RichText::new("Export").color(egui::Color32::WHITE)).fill(ACCENT)).clicked() {
                    self.workspace = Workspace::Export;
                }
                ui.label(egui::RichText::new(&self.status).color(TEXT_DIM).size(12.0));
                ui.add_space(ui.available_width() / 2.0 - 140.0);
                let dirty = if self.project != self.committed || !self.undo.is_empty() { " - Edited" } else { "" };
                ui.label(egui::RichText::new(format!("{}{}", self.project.name, dirty)).size(14.0));
            });
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.tick(&ctx);

        egui::Panel::top("menu").frame(egui::Frame::new().fill(PANEL_DARK).inner_margin(egui::Margin::symmetric(6, 2))).show_inside(ui, |ui| self.menu_bar(ui));
        egui::Panel::top("tabs")
            .exact_size(32.0)
            .frame(egui::Frame::new().fill(PANEL).stroke(egui::Stroke::new(1.0, BORDER)))
            .show_inside(ui, |ui| self.tab_bar(ui));

        match self.workspace {
            Workspace::Edit | Workspace::Color => {
                if !self.float_timeline {
                    egui::Panel::bottom("timeline").resizable(true).default_size(330.0).min_size(200.0).frame(panel_frame()).show_inside(ui, |ui| self.timeline_ui(ui));
                }
                if !self.float_project {
                    egui::Panel::left("project").resizable(true).default_size(330.0).min_size(220.0).frame(panel_frame()).show_inside(ui, |ui| self.project_panel(ui));
                }
                if !self.float_inspector {
                    egui::Panel::right("right").resizable(true).default_size(if self.workspace == Workspace::Color { 400.0 } else { 350.0 }).min_size(280.0).frame(panel_frame()).show_inside(ui, |ui| self.right_panel(ui));
                }
                egui::CentralPanel::default().frame(panel_frame()).show_inside(ui, |ui| self.monitor_ui(ui, true));

                if self.float_project {
                    let mut open = true;
                    egui::Window::new("Project").id(egui::Id::new("floating_project")).open(&mut open)
                        .default_size([330.0, 400.0]).min_width(220.0).show(&ctx, |ui| self.project_panel(ui));
                    self.float_project = open;
                }
                if self.float_inspector {
                    let mut open = true;
                    egui::Window::new("Inspector").id(egui::Id::new("floating_inspector")).open(&mut open)
                        .default_size([350.0, 500.0]).min_width(280.0).show(&ctx, |ui| self.right_panel(ui));
                    self.float_inspector = open;
                }
                if self.float_timeline {
                    let mut open = true;
                    egui::Window::new("Timeline").id(egui::Id::new("floating_timeline")).open(&mut open)
                        .default_size([900.0, 330.0]).min_size([400.0, 200.0]).show(&ctx, |ui| self.timeline_ui(ui));
                    self.float_timeline = open;
                }
            }
            Workspace::Import => {
                egui::Panel::right("import_src").resizable(true).default_size(520.0).frame(panel_frame()).show_inside(ui, |ui| {
                    self.source_tab = true;
                    self.monitor_ui(ui, false);
                });
                egui::CentralPanel::default().frame(panel_frame()).show_inside(ui, |ui| self.project_panel(ui));
            }
            Workspace::Graphics => {
                egui::Panel::bottom("layers").resizable(true).default_size(300.0).min_size(180.0).frame(panel_frame()).show_inside(ui, |ui| self.layer_timeline(ui));
                egui::Panel::left("effect_controls").resizable(true).default_size(340.0).min_size(260.0).frame(panel_frame()).show_inside(ui, |ui| self.effect_controls_panel(ui));
                egui::Panel::right("info").resizable(true).default_size(260.0).min_size(200.0).frame(panel_frame()).show_inside(ui, |ui| self.info_effects_panel(ui));
                egui::CentralPanel::default().frame(panel_frame()).show_inside(ui, |ui| self.comp_viewer(ui));
            }
            Workspace::Export => {
                egui::CentralPanel::default().frame(panel_frame()).show_inside(ui, |ui| self.export_ui(ui));
            }
        }
        let dims = (self.renderer.w, self.renderer.h);
        if dims.0 > 0 {
            self.tool_windows(&ctx, dims);
        }
        self.end_frame(&ctx);
    }
}
