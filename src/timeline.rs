use crate::app::{App, Tool};
use crate::model::*;
use crate::ui_kit::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind};

#[derive(Clone, Copy, PartialEq)]
pub enum DragMode {
    Move,
    TrimL,
    TrimR,
    Scrub,
    RippleL,
    RippleR,
    RollL,
    RollR,
    Slip,
    Slide,
    RateL,
    RateR,
    Pan,
}

#[derive(Clone)]
pub struct Drag {
    pub mode: DragMode,
    pub primary: Id,
    pub ids: Vec<Id>,
    /// (id, start, duration, src_in, track)
    pub orig: Vec<(Id, f64, f64, f64, usize)>,
    pub grab_dt: f64,
}

pub fn pseudo_wave(id: Id, t: f64) -> f32 {
    let a = id as f32 * 1.7;
    let t = t as f32;
    (((a + t * 7.0).sin() * 0.5 + 0.5) * 0.45 + ((t * 23.0 + a).sin() * 0.5 + 0.5) * 0.4 + 0.12).clamp(0.05, 1.0)
}

struct Geo {
    content: Rect,
    ruler: Rect,
    rows: Vec<(usize, f32, f32)>,
    pps: f64,
    scroll: f64,
}

impl Geo {
    fn t_of(&self, x: f32) -> f64 {
        self.scroll + (x - self.content.left()) as f64 / self.pps
    }
    fn x_of(&self, t: f64) -> f32 {
        self.content.left() + ((t - self.scroll) * self.pps) as f32
    }
    fn row_at(&self, y: f32) -> Option<usize> {
        self.rows.iter().find(|(_, y0, h)| y >= *y0 && y < y0 + h).map(|r| r.0)
    }
    fn row_rect(&self, ti: usize) -> Option<Rect> {
        self.rows
            .iter()
            .find(|r| r.0 == ti)
            .map(|(_, y0, h)| Rect::from_min_max(pos2(self.content.left(), *y0), pos2(self.content.right(), y0 + h)))
    }
}

const HEADER_W: f32 = 118.0;
const METER_W: f32 = 34.0;
const RULER_H: f32 = 22.0;

impl App {
    pub fn timeline_ui(&mut self, ui: &mut egui::Ui) {
        self.timeline_toolbar(ui);
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        if rect.width() < 200.0 || rect.height() < 80.0 {
            return;
        }
        let content = Rect::from_min_max(pos2(rect.left() + HEADER_W, rect.top() + RULER_H), pos2(rect.right() - METER_W, rect.bottom()));
        let ruler = Rect::from_min_max(pos2(content.left(), rect.top()), pos2(content.right(), rect.top() + RULER_H));
        let n = self.project.tracks.len();
        let th = match self.track_h { 0 => 24.0, 2 => 78.0, _ => ((content.height() - 4.0) / n as f32).clamp(24.0, 58.0) };
        let order: Vec<usize> = (0..n)
            .rev()
            .filter(|&i| self.project.tracks[i].kind == TrackKind::Video)
            .chain((0..n).filter(|&i| self.project.tracks[i].kind == TrackKind::Audio))
            .collect();
        let rows: Vec<(usize, f32, f32)> = order.iter().enumerate().map(|(k, &ti)| (ti, content.top() + 2.0 + k as f32 * th, th - 2.0)).collect();
        // keep the playhead visible while playing
        let vis = content.width() as f64 / self.pps;
        if self.playing {
            if self.playhead > self.scroll + vis * 0.95 {
                self.scroll = self.playhead - vis * 0.1;
            } else if self.playhead < self.scroll {
                self.scroll = self.playhead;
            }
        }
        self.scroll = self.scroll.max(0.0);
        let geo = Geo { content, ruler, rows, pps: self.pps, scroll: self.scroll };

        let resp = ui.interact(Rect::from_min_max(pos2(content.left(), rect.top()), content.right_bottom()), ui.id().with("tl_canvas"), Sense::click_and_drag());
        self.timeline_input(ui, &resp, &geo);
        let painter = ui.painter_at(rect);
        self.draw_timeline(ui, &painter, rect, &geo);

        // drag & drop from project panel
        if resp.dnd_hover_payload::<Id>().is_some() {
            if let Some(p) = ui.input(|i| i.pointer.hover_pos()) {
                painter.line_segment([pos2(p.x, content.top()), pos2(p.x, content.bottom())], Stroke::new(2.0, ACCENT));
            }
        }
        if let Some(mid) = resp.dnd_release_payload::<Id>() {
            if let Some(p) = ui.input(|i| i.pointer.hover_pos()) {
                let t = self.snap_time(geo.t_of(p.x), &[], geo.pps).max(0.0);
                if let Some(c) = self.project.place_media(*mid, t, geo.row_at(p.y)) {
                    self.sel_clip = Some(c);
                } else {
                    self.status = "No free space for that clip".into();
                }
            }
        }
    }

    fn timeline_toolbar(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::horizontal().id_salt("timeline_toolbar_scroll").show(ui, |ui| ui.horizontal(|ui| {
            ui.label(egui::RichText::new(timecode(self.playhead, self.project.fps)).color(ACCENT).monospace().size(20.0));
            ui.add_space(12.0);
            for (tool, _, tip) in Tool::PALETTE {
                let icon = match tool {
                    Tool::Select => Icon::Select, Tool::TrackFwd => Icon::TrackForward,
                    Tool::TrackBwd => Icon::TrackBackward, Tool::Ripple => Icon::Ripple,
                    Tool::Rolling => Icon::Rolling, Tool::RateStretch => Icon::Rate,
                    Tool::Razor => Icon::Razor, Tool::Slip => Icon::Slip, Tool::Slide => Icon::Slide,
                    Tool::Pen => Icon::Pen, Tool::Rect => Icon::Rectangle, Tool::Ellipse => Icon::Ellipse,
                    Tool::Hand => Icon::Hand, Tool::Zoom => Icon::Zoom, Tool::Type => Icon::Type,
                };
                if icon_button(ui, icon, self.tool == tool, 26.0, tip).clicked() {
                    self.tool = tool;
                }
            }
            if icon_button(ui, Icon::Magnet, self.snap, 26.0, "Snapping").clicked() {
                self.snap = !self.snap;
            }
            if icon_button(ui, Icon::Marker, false, 26.0, "Add marker (M)").clicked() {
                self.project.markers.push(self.playhead);
            }
            if icon_button(ui, Icon::Razor, false, 26.0, "Add edit at playhead (Ctrl+K)").clicked() {
                self.split_at_playhead();
            }
            if icon_button(ui, Icon::RippleDelete, false, 26.0, "Ripple delete (Shift+Del)").clicked() {
                self.delete_selected(true);
            }
            egui::ComboBox::from_id_salt("trkh").selected_text(format!("Height: {}", ["S", "M", "L"][self.track_h as usize])).show_ui(ui, |ui| {
                for (i, n) in ["Small", "Medium", "Large"].iter().enumerate() {
                    ui.selectable_value(&mut self.track_h, i as u8, *n);
                }
            });
            if icon_button(ui, Icon::Trash, false, 26.0, "Delete (Del) - Shift+Del ripples").clicked() {
                self.delete_selected(false);
            }
            if icon_button(ui, Icon::Fit, false, 26.0, "Zoom to fit (\\)").clicked() {
                let w = ui.clip_rect().width().max(200.0);
                self.zoom_fit(w);
            }
            ui.add_sized([100.0, 20.0], egui::Slider::new(&mut self.pps, 6.0..=600.0).logarithmic(true).show_value(false));
        }));
    }

    pub fn snap_time(&self, t: f64, exclude: &[Id], pps: f64) -> f64 {
        if !self.snap {
            return t;
        }
        let tol = 8.0 / pps;
        let mut best = (tol, t);
        let mut consider = |c: f64| {
            let d = (c - t).abs();
            if d < best.0 {
                best = (d, c);
            }
        };
        consider(0.0);
        consider(self.playhead);
        for m in &self.project.markers {
            consider(*m);
        }
        for tr in &self.project.tracks {
            for c in tr.clips.iter().filter(|c| !exclude.contains(&c.id)) {
                consider(c.start);
                consider(c.end());
            }
        }
        best.1
    }

    fn hit_clip(&self, geo: &Geo, p: Pos2) -> Option<(usize, Id, DragMode)> {
        let ti = geo.row_at(p.y)?;
        let t = geo.t_of(p.x);
        let c = self.project.tracks[ti].clips.iter().find(|c| t >= c.start && t < c.end())?;
        let (x0, x1) = (geo.x_of(c.start), geo.x_of(c.end()));
        let zone = if p.x - x0 < 7.0 {
            DragMode::TrimL
        } else if x1 - p.x < 7.0 {
            DragMode::TrimR
        } else {
            DragMode::Move
        };
        Some((ti, c.id, zone))
    }

    fn timeline_input(&mut self, ui: &mut egui::Ui, resp: &egui::Response, geo: &Geo) {
        // zoom / scroll
        if resp.hovered() {
            let (zoom, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
            if (zoom - 1.0).abs() > 1e-4 {
                if let Some(p) = ui.input(|i| i.pointer.hover_pos()) {
                    let t = geo.t_of(p.x);
                    self.pps = (self.pps * zoom as f64).clamp(6.0, 800.0);
                    self.scroll = (t - (p.x - geo.content.left()) as f64 / self.pps).max(0.0);
                }
            } else if scroll.x.abs() + scroll.y.abs() > 0.0 {
                self.scroll = (self.scroll - (scroll.x + scroll.y) as f64 / self.pps).max(0.0);
            }
        }
        let pos = resp.interact_pointer_pos();
        if resp.drag_started() {
            if let Some(o) = ui.input(|i| i.pointer.press_origin()) {
                let (sh, al) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt));
                self.tl_begin_drag(o, geo, sh, al);
            }
        }
        if resp.dragged() {
            if let Some(p) = pos {
                self.tl_update_drag(p, geo);
            }
        }
        if resp.drag_stopped() {
            self.tl_drag = None;
        }
        if resp.clicked() {
            if let Some(p) = pos {
                if geo.ruler.contains(p) {
                    self.playing = false;
                    self.seek(geo.t_of(p.x).max(0.0));
                } else if let Some((ti, id, _)) = self.hit_clip(geo, p) {
                    let (shift, alt) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt));
                    if self.tool == Tool::Razor && !self.project.tracks[ti].locked {
                        let t = self.snap_time(geo.t_of(p.x), &[], geo.pps);
                        self.razor_at(id, t, shift);
                    } else if self.tool == Tool::Zoom {
                        let f = if alt { 0.6 } else { 1.6 };
                        self.pps = (self.pps * f).clamp(6.0, 800.0);
                    } else {
                        self.sel_clip = Some(id);
                        self.sel_layer = None;
                    }
                } else {
                    self.sel_clip = None;
                }
            }
        }
        if resp.secondary_clicked() {
            if let Some(p) = pos {
                self.ctx_clip = self.hit_clip(geo, p).map(|h| h.1);
                if let Some(id) = self.ctx_clip {
                    self.sel_clip = Some(id);
                }
            }
        }
        resp.context_menu(|ui| {
            if let Some(id) = self.ctx_clip {
                if ui.button("Add Edit at Playhead").clicked() {
                    let t = self.playhead;
                    self.project.split(id, t);
                    ui.close();
                }
                if ui.button("Delete").clicked() {
                    self.sel_clip = Some(id);
                    self.delete_selected(false);
                    ui.close();
                }
                if ui.button("Ripple Delete").clicked() {
                    self.sel_clip = Some(id);
                    self.delete_selected(true);
                    ui.close();
                }
                if ui.button("Unlink").clicked() {
                    if let Some(c) = self.project.clip(id).map(|c| c.group) {
                        for t in &mut self.project.tracks {
                            for k in t.clips.iter_mut().filter(|k| k.group == c) {
                                k.group = 0;
                            }
                        }
                    }
                    ui.close();
                }
            } else {
                ui.label("No clip here");
            }
        });
    }

    fn tl_begin_drag(&mut self, o: Pos2, geo: &Geo, ui_shift: bool, alt_dup: bool) {
        if geo.ruler.contains(o) {
            self.tl_drag = Some(Drag { mode: DragMode::Scrub, primary: 0, ids: vec![], orig: vec![], grab_dt: 0.0 });
            return;
        }
        if self.tool == Tool::Hand {
            self.tl_drag = Some(Drag { mode: DragMode::Pan, primary: 0, ids: vec![], orig: vec![], grab_dt: geo.t_of(o.x) });
            return;
        }
        if matches!(self.tool, Tool::Razor | Tool::Zoom | Tool::Type | Tool::Pen | Tool::Rect | Tool::Ellipse) {
            return;
        }
        let Some((ti, id, mode)) = self.hit_clip(geo, o) else { return };
        if self.project.tracks[ti].locked {
            return;
        }
        self.sel_clip = Some(id);
        self.sel_layer = None;
        let edge = mode != DragMode::Move;
        let left = mode == DragMode::TrimL;
        let mode = match (self.tool, edge) {
            (Tool::Ripple, true) => if left { DragMode::RippleL } else { DragMode::RippleR },
            (Tool::Rolling, true) => if left { DragMode::RollL } else { DragMode::RollR },
            (Tool::RateStretch, true) => if left { DragMode::RateL } else { DragMode::RateR },
            (Tool::Slip, false) => DragMode::Slip,
            (Tool::Slide, false) => DragMode::Slide,
            (_, e) => if e { mode } else { DragMode::Move },
        };
        let special = matches!(mode, DragMode::RippleL | DragMode::RippleR | DragMode::RollL | DragMode::RollR | DragMode::Slip | DragMode::Slide | DragMode::RateL | DragMode::RateR);
        let mut ids = if mode == DragMode::Move { self.project.group_ids(id) } else { vec![id] };
        if mode == DragMode::Move && matches!(self.tool, Tool::TrackFwd | Tool::TrackBwd) {
            let shift = ui_shift;
            ids = self.track_select(ti, geo.t_of(o.x), self.tool == Tool::TrackFwd, shift);
        }
        if special {
            self.tl_drag = Some(Drag { mode, primary: id, ids, orig: vec![], grab_dt: self.snap_time(geo.t_of(o.x), &[id], geo.pps) });
            return;
        }
        if mode == DragMode::Move && alt_dup {
            let mut map = Vec::new();
            for gid in ids.clone() {
                if let Some((t2, c2)) = self.project.find_clip(gid) {
                    let mut n = self.project.tracks[t2].clips[c2].clone();
                    n.id = self.project.new_id();
                    map.push((gid, n.id, t2, n));
                }
            }
            let g = self.project.new_id();
            ids = map.iter().map(|m| m.1).collect();
            for (_, _, t2, mut n) in map.clone() {
                if n.group != 0 { n.group = g; }
                self.project.tracks[t2].clips.push(n);
            }
            if let Some(m) = map.iter().find(|m| m.0 == id) { self.sel_clip = Some(m.1); }
        }
        let id = if mode == DragMode::Move && alt_dup { self.sel_clip.unwrap_or(id) } else { id };
        let orig = ids
            .iter()
            .filter_map(|i| {
                let (t, c) = self.project.find_clip(*i)?;
                let k = &self.project.tracks[t].clips[c];
                Some((k.id, k.start, k.duration, k.src_in, t))
            })
            .collect();
        let start = self.project.clip(id).map(|c| c.start).unwrap_or(0.0);
        self.tl_drag = Some(Drag { mode, primary: id, ids, orig, grab_dt: geo.t_of(o.x) - start });
    }

    fn tl_update_drag(&mut self, p: Pos2, geo: &Geo) {
        let Some(d) = self.tl_drag.clone() else { return };
        let pt = geo.t_of(p.x);
        match d.mode {
            DragMode::RippleL | DragMode::RippleR | DragMode::RollL | DragMode::RollR | DragMode::Slip | DragMode::Slide | DragMode::RateL | DragMode::RateR => self.special_drag(&d, pt, geo.pps),
            DragMode::Pan => self.scroll = (self.scroll + d.grab_dt - pt).max(0.0),
            DragMode::Scrub => {
                self.playing = false;
                self.seek(self.snap_time(pt.max(0.0), &[], geo.pps));
            }
            DragMode::Move => {
                let Some(&(_, s0, dur, _, t0)) = d.orig.iter().find(|o| o.0 == d.primary) else { return };
                let mut ns = pt - d.grab_dt;
                if self.snap {
                    let a = self.snap_time(ns, &d.ids, geo.pps);
                    let b = self.snap_time(ns + dur, &d.ids, geo.pps) - dur;
                    ns = if (a - ns).abs() <= (b - ns).abs() && (a - ns).abs() > 0.0 || (b - ns).abs() == 0.0 { a } else { b };
                }
                ns = ns.max(0.0);
                let delta = ns - s0;
                let kind = self.project.tracks[t0].kind;
                let target_primary = match geo.row_at(p.y) {
                    Some(r) if self.project.tracks[r].kind == kind && !self.project.tracks[r].locked => r,
                    _ => t0,
                };
                let plan: Vec<(Id, usize, f64, f64)> = d
                    .orig
                    .iter()
                    .map(|&(id, s, du, _, tr)| (id, if id == d.primary { target_primary } else { tr }, (s + delta).max(0.0), du))
                    .collect();
                if plan.iter().all(|&(_, tr, s, du)| self.project.fits(tr, s, du, &d.ids)) {
                    for &(id, tr, s, _) in &plan {
                        if let Some((ti, ci)) = self.project.find_clip(id) {
                            let mut c = self.project.tracks[ti].clips.remove(ci);
                            c.start = s;
                            self.project.tracks[tr].clips.push(c);
                        }
                    }
                    for t in &mut self.project.tracks {
                        t.clips.sort_by(|a, b| a.start.total_cmp(&b.start));
                    }
                }
            }
            DragMode::TrimL | DragMode::TrimR => {
                let Some(&(id, s0, du0, si0, ti)) = d.orig.first() else { return };
                let end0 = s0 + du0;
                let limited = self.clip_limited(id);
                let max_len = self.clip_max_len(id);
                if d.mode == DragMode::TrimL {
                    let mut ns = self.snap_time(pt, &[id], geo.pps);
                    let mut lo = self.project.prev_end(ti, end0, id);
                    if limited {
                        lo = lo.max(s0 - si0);
                    }
                    if let Some(m) = max_len {
                        lo = lo.max(end0 - m);
                    }
                    ns = ns.clamp(lo, end0 - MIN_CLIP);
                    if let Some(c) = self.project.clip_mut(id) {
                        c.src_in = si0 + (ns - s0);
                        c.start = ns;
                        c.duration = end0 - ns;
                    }
                } else {
                    let mut ne = self.snap_time(pt, &[id], geo.pps);
                    let mut hi = self.project.next_start(ti, s0 + MIN_CLIP, id);
                    if let Some(m) = max_len {
                        hi = hi.min(s0 + (m - si0).max(MIN_CLIP));
                    }
                    ne = ne.clamp(s0 + MIN_CLIP, hi);
                    if let Some(c) = self.project.clip_mut(id) {
                        c.duration = ne - s0;
                    }
                }
            }
        }
    }

    /// True for clips whose source in-point can't go negative (real footage).
    fn clip_limited(&self, id: Id) -> bool {
        matches!(self.clip_media_kind(id), Some(MediaKind::Video | MediaKind::Audio))
    }

    fn clip_max_len(&self, id: Id) -> Option<f64> {
        let c = self.project.clip(id)?;
        match self.clip_media_kind(id)? {
            MediaKind::Video | MediaKind::Audio => match &c.kind {
                ClipKind::Media(m) => self.project.media(*m).map(|m| m.duration),
                _ => None,
            },
            _ => None,
        }
    }

    fn clip_media_kind(&self, id: Id) -> Option<MediaKind> {
        match &self.project.clip(id)?.kind {
            ClipKind::Media(m) => self.project.media(*m).map(|m| m.kind.clone()),
            _ => None,
        }
    }

    fn draw_timeline(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, g: &Geo) {
        p.rect_filled(rect, 0.0, Color32::from_rgb(24, 24, 24));
        // ruler
        p.rect_filled(g.ruler, 0.0, Color32::from_rgb(30, 30, 30));
        let steps = [1.0 / 30.0, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0];
        let step = steps.iter().copied().find(|s| s * g.pps >= 90.0).unwrap_or(600.0);
        let mut t = (g.scroll / step).floor() * step;
        while g.x_of(t) < g.content.right() {
            let x = g.x_of(t);
            if x >= g.content.left() - 1.0 {
                p.line_segment([pos2(x, g.ruler.bottom() - 8.0), pos2(x, g.ruler.bottom())], Stroke::new(1.0, TEXT_DIM));
                p.text(pos2(x + 3.0, g.ruler.top() + 2.0), Align2::LEFT_TOP, timecode(t, self.project.fps), FontId::monospace(10.0), TEXT_DIM);
            }
            let sub = x + (g.x_of(t + step) - x) / 2.0;
            if sub >= g.content.left() {
                p.line_segment([pos2(sub, g.ruler.bottom() - 4.0), pos2(sub, g.ruler.bottom())], Stroke::new(1.0, Color32::from_rgb(80, 80, 80)));
            }
            t += step;
        }
        // in/out range
        if let (Some(a), Some(b)) = (self.project.in_pt, self.project.out_pt) {
            let r = Rect::from_min_max(pos2(g.x_of(a.min(b)).max(g.content.left()), g.ruler.bottom() - 4.0), pos2(g.x_of(a.max(b)).min(g.content.right()), g.ruler.bottom()));
            if r.width() > 0.0 {
                p.rect_filled(r, 0.0, ACCENT.gamma_multiply(0.9));
            }
        }
        let body = p.with_clip_rect(Rect::from_min_max(pos2(g.content.left(), g.ruler.bottom()), g.content.right_bottom()));
        let head = p.with_clip_rect(Rect::from_min_max(pos2(rect.left(), g.ruler.bottom()), pos2(g.content.left(), rect.bottom())));
        let mut toggles: Vec<(usize, bool)> = Vec::new();
        for &(ti, y0, h) in &g.rows {
            let tr = &self.project.tracks[ti];
            let row = Rect::from_min_max(pos2(g.content.left(), y0), pos2(g.content.right(), y0 + h));
            let shade = if tr.kind == TrackKind::Video { 31 } else { 27 };
            body.rect_filled(row, 0.0, Color32::from_rgb(shade, shade, shade + 2));
            // header
            let hr = Rect::from_min_max(pos2(rect.left() + 2.0, y0), pos2(g.content.left() - 2.0, y0 + h));
            let hc = if tr.kind == TrackKind::Video { Color32::from_rgb(28, 64, 120) } else { Color32::from_rgb(40, 40, 44) };
            head.rect_filled(hr, 2.0, hc);
            head.text(hr.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, &tr.name, FontId::proportional(13.0), Color32::WHITE);
            let ib = 18.0;
            let r1 = Rect::from_min_size(pos2(hr.right() - ib * 2.0 - 8.0, hr.center().y - ib / 2.0), vec2(ib, ib));
            let r2 = Rect::from_min_size(pos2(hr.right() - ib - 4.0, hr.center().y - ib / 2.0), vec2(ib, ib));
            let s1 = ui.interact(r1, ui.id().with(("tvis", ti)), Sense::click());
            let s2 = ui.interact(r2, ui.id().with(("tlock", ti)), Sense::click());
            let vis_on = !tr.muted;
            if tr.kind == TrackKind::Video {
                draw_icon(&head, Icon::Eye, r1.shrink(3.0), if vis_on { Color32::WHITE } else { Color32::from_rgb(90, 90, 90) });
            } else {
                head.text(r1.center(), Align2::CENTER_CENTER, "M", FontId::proportional(12.0), if tr.muted { Color32::from_rgb(235, 180, 40) } else { TEXT_DIM });
            }
            draw_icon(&head, Icon::Lock, r2.shrink(4.0), if tr.locked { ACCENT } else { Color32::from_rgb(110, 110, 110) });
            if s1.clicked() {
                toggles.push((ti, false));
            }
            if s2.clicked() {
                toggles.push((ti, true));
            }
            // clips
            for c in &tr.clips {
                let (x0, x1) = (g.x_of(c.start), g.x_of(c.end()));
                if x1 < g.content.left() || x0 > g.content.right() {
                    continue;
                }
                let cr = Rect::from_min_max(pos2(x0, y0 + 1.0), pos2(x1, y0 + h - 1.0));
                let (fill, accent_wave) = self.clip_style(c, tr.kind);
                let fill = if tr.muted { fill.gamma_multiply(0.45) } else { fill };
                body.rect_filled(cr, 2.0, fill);
                if tr.kind == TrackKind::Audio {
                    let mid = cr.center().y;
                    let mut x = x0.max(g.content.left());
                    let xe = x1.min(g.content.right());
                    let half = (h - 6.0) / 2.0;
                    while x < xe {
                        let tt = g.t_of(x) - c.start + c.src_in;
                        let a = pseudo_wave(c.id, tt) * c.volume.min(1.5) * half;
                        body.line_segment([pos2(x, mid - a), pos2(x, mid + a)], Stroke::new(1.0, accent_wave));
                        x += 2.0;
                    }
                } else if let ClipKind::Media(m) = &c.kind {
                    if let Some(tex) = self.thumbs.get(m) {
                        let th = (h - 16.0).max(10.0);
                        let tw = th * 16.0 / 9.0;
                        let mut x = x0;
                        while x < x1 && x < g.content.right() && tw > 8.0 {
                            let w = tw.min(x1 - x);
                            if x + w > g.content.left() {
                                let uv_w = w / tw;
                                body.image(
                                    tex.id(),
                                    Rect::from_min_size(pos2(x, cr.top() + 14.0), vec2(w, th)),
                                    Rect::from_min_max(pos2(0.0, 0.0), pos2(uv_w, 1.0)),
                                    Color32::WHITE.gamma_multiply(0.9),
                                );
                            }
                            x += tw;
                        }
                    }
                }
                let lx = x0.max(g.content.left()) + 4.0;
                body.with_clip_rect(cr).text(pos2(lx, cr.top() + 2.0), Align2::LEFT_TOP, &c.name, FontId::proportional(11.0), Color32::WHITE);
                if !c.grade.is_identity() {
                    body.text(pos2(x1 - 14.0, cr.top() + 2.0), Align2::LEFT_TOP, "fx", FontId::proportional(11.0), Color32::from_rgb(190, 130, 230));
                }
                let sel = self.sel_clip == Some(c.id);
                body.rect_stroke(cr, 2.0, Stroke::new(if sel { 2.0 } else { 1.0 }, if sel { Color32::WHITE } else { Color32::from_black_alpha(110) }), StrokeKind::Inside);
            }
            if tr.locked {
                body.rect_filled(row, 0.0, Color32::from_black_alpha(70));
            }
        }
        for (ti, lock) in toggles {
            let tr = &mut self.project.tracks[ti];
            if lock {
                tr.locked = !tr.locked;
            } else {
                tr.muted = !tr.muted;
            }
        }
        // markers
        for m in &self.project.markers {
            let x = g.x_of(*m);
            if x >= g.content.left() && x <= g.content.right() {
                p.add(egui::Shape::convex_polygon(
                    vec![pos2(x - 4.0, g.ruler.bottom() - 10.0), pos2(x + 4.0, g.ruler.bottom() - 10.0), pos2(x, g.ruler.bottom() - 2.0)],
                    Color32::from_rgb(120, 190, 90),
                    Stroke::NONE,
                ));
                body.line_segment([pos2(x, g.ruler.bottom()), pos2(x, rect.bottom())], Stroke::new(1.0, Color32::from_rgba_unmultiplied(120, 190, 90, 70)));
            }
        }
        // playhead
        let hx = g.x_of(self.playhead);
        if hx >= g.content.left() - 6.0 && hx <= g.content.right() + 6.0 {
            p.line_segment([pos2(hx, g.ruler.top() + 8.0), pos2(hx, rect.bottom())], Stroke::new(1.5, ACCENT));
            p.add(egui::Shape::convex_polygon(
                vec![pos2(hx - 7.0, g.ruler.top() + 2.0), pos2(hx + 7.0, g.ruler.top() + 2.0), pos2(hx + 7.0, g.ruler.top() + 11.0), pos2(hx, g.ruler.top() + 18.0), pos2(hx - 7.0, g.ruler.top() + 11.0)],
                ACCENT,
                Stroke::NONE,
            ));
        }
        self.draw_meter(&p.with_clip_rect(rect), Rect::from_min_max(pos2(g.content.right() + 6.0, g.ruler.bottom() + 2.0), pos2(rect.right() - 4.0, rect.bottom() - 4.0)));
    }

    fn clip_style(&self, c: &Clip, track: TrackKind) -> (Color32, Color32) {
        match &c.kind {
            ClipKind::Graphics(_) => (CLIP_GFX, Color32::WHITE),
            ClipKind::Media(m) => match self.project.media(*m).map(|m| &m.kind) {
                Some(MediaKind::Image) | Some(MediaKind::Bars) | Some(MediaKind::Matte(_)) => (CLIP_STILL, Color32::WHITE),
                _ if track == TrackKind::Audio => (CLIP_AUDIO, Color32::from_rgb(40, 200, 90)),
                _ => (CLIP_VIDEO, Color32::WHITE),
            },
        }
    }

    fn draw_meter(&self, p: &egui::Painter, r: Rect) {
        let bar = Rect::from_min_max(pos2(r.left() + 14.0, r.top()), pos2(r.left() + 22.0, r.bottom()));
        p.rect_filled(bar, 1.0, Color32::from_rgb(14, 14, 14));
        let db = if self.meter > 1e-3 { 20.0 * self.meter.log10() } else { -60.0 };
        let frac = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
        let fill = Rect::from_min_max(pos2(bar.left(), bar.bottom() - bar.height() * frac), bar.right_bottom());
        let col = if db > -6.0 { Color32::from_rgb(230, 60, 50) } else if db > -18.0 { Color32::from_rgb(235, 200, 40) } else { Color32::from_rgb(40, 200, 90) };
        p.rect_filled(fill, 0.0, col);
        for d in [0, -6, -12, -24, -36, -48] {
            let y = bar.bottom() - bar.height() * ((d as f32 + 60.0) / 60.0);
            p.text(pos2(bar.left() - 2.0, y), Align2::RIGHT_CENTER, format!("{d}"), FontId::monospace(8.0), TEXT_DIM);
        }
    }
}
