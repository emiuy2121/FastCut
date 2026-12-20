//! Premiere-style timeline editing operations: clipboard, insert/overwrite,
//! lift/extract, extend edit and the special drag tools (ripple, rolling,
//! slip, slide, rate stretch).
use crate::app::App;
use crate::model::*;
use crate::timeline::{Drag, DragMode};

pub type ClipEntry = (usize, Clip, f64);

fn limited(p: &Project, c: &Clip) -> Option<f64> {
    match &c.kind {
        ClipKind::Media(m) => p.media(*m).and_then(|m| if matches!(m.kind, MediaKind::Video | MediaKind::Audio) { Some(m.duration) } else { None }),
        _ => None,
    }
}

/// Timeline seconds of extra source available after the clip's end.
fn room_after(p: &Project, c: &Clip) -> f64 {
    match limited(p, c) {
        Some(d) => ((d - c.src_in - c.duration * c.x.speed) / c.x.speed).max(0.0),
        None => f64::INFINITY,
    }
}

/// Timeline seconds of extra source available before the clip's start.
fn room_before(p: &Project, c: &Clip) -> f64 {
    match limited(p, c) {
        Some(_) => (c.src_in / c.x.speed).max(0.0),
        None => f64::INFINITY,
    }
}

impl Project {
    /// Removes/trims everything on `track` inside [a,b).
    pub fn clear_range(&mut self, track: usize, a: f64, b: f64) {
        let mut extra = Vec::new();
        let tr = &mut self.tracks[track];
        tr.clips.retain_mut(|c| {
            if c.end() <= a + 1e-6 || c.start >= b - 1e-6 {
                return true;
            }
            if c.start >= a - 1e-6 && c.end() <= b + 1e-6 {
                return false;
            }
            if c.start < a && c.end() > b {
                let mut right = c.clone();
                let off = b - c.start;
                right.start = b;
                right.duration = c.end() - b;
                right.src_in = c.src_in + off * c.x.speed;
                extra.push(right);
                c.duration = a - c.start;
            } else if c.start < a {
                c.duration = a - c.start;
            } else {
                let off = b - c.start;
                c.src_in += off * c.x.speed;
                c.duration -= off;
                c.start = b;
            }
            true
        });
        for mut r in extra {
            r.id = self.next_id;
            self.next_id += 1;
            self.tracks[track].clips.push(r);
        }
        self.tracks[track].clips.sort_by(|x, y| x.start.total_cmp(&y.start));
    }

    /// Opens a gap of `len` seconds at `t` on the given tracks (splitting straddling clips).
    pub fn open_gap(&mut self, tracks: &[usize], t: f64, len: f64) {
        for &ti in tracks {
            let straddle = self.tracks[ti].clips.iter().find(|c| c.start < t - 1e-6 && c.end() > t + 1e-6).map(|c| c.id);
            if let Some(id) = straddle {
                // split only this clip (no linked clips)
                let g = self.clip(id).map(|c| c.group).unwrap_or(0);
                if let Some(c) = self.clip_mut(id) {
                    c.group = 0;
                }
                self.split(id, t);
                if let Some(c) = self.clip_mut(id) {
                    c.group = g;
                }
            }
            for c in &mut self.tracks[ti].clips {
                if c.start >= t - 1e-6 {
                    c.start += len;
                }
            }
        }
    }
}

impl App {
    pub fn set_tool(&mut self, tool: crate::app::Tool) {
        use crate::app::Tool;
        self.tool = tool;
        match tool {
            Tool::Type => {
                self.add_layer(LayerKind::Text { text: "New title".into(), size: 120.0, color: [255, 255, 255], bold: true }, "Text");
                self.tool = Tool::Select;
            }
            Tool::Rect => {
                self.add_layer(LayerKind::Rect { w: 500.0, h: 260.0, radius: 24.0, color: [45, 140, 235] }, "Rectangle");
                self.tool = Tool::Select;
            }
            Tool::Ellipse => {
                self.add_layer(LayerKind::Ellipse { w: 400.0, h: 400.0, color: [235, 90, 90] }, "Ellipse");
                self.tool = Tool::Select;
            }
            Tool::Pen => {
                self.status = "Pen: shape paths are approximated by Rectangle/Ellipse layers in this build".into();
                self.tool = Tool::Select;
            }
            _ => {}
        }
    }
    fn sel_group(&self) -> Vec<Id> {
        self.sel_clip.map(|id| self.project.group_ids(id)).unwrap_or_default()
    }

    pub fn copy_selection(&mut self, cut: bool) {
        let ids = self.sel_group();
        if ids.is_empty() {
            return;
        }
        let mut v: Vec<(usize, Clip)> = ids.iter().filter_map(|i| self.project.find_clip(*i).map(|(t, c)| (t, self.project.tracks[t].clips[c].clone()))).collect();
        let t0 = v.iter().map(|(_, c)| c.start).fold(f64::INFINITY, f64::min);
        self.clipboard = v.drain(..).map(|(t, c)| (t, c.clone(), c.start - t0)).collect();
        self.status = format!("{} clip(s) copied", self.clipboard.len());
        if cut {
            self.project.delete_clips(&ids, false);
            self.sel_clip = None;
        }
    }

    pub fn paste(&mut self, insert: bool) {
        if self.clipboard.is_empty() {
            return;
        }
        let at = self.playhead;
        let len = self.clipboard.iter().map(|(_, c, r)| r + c.duration).fold(0.0, f64::max);
        let tracks: Vec<usize> = self.clipboard.iter().map(|e| e.0).collect();
        if insert {
            let all: Vec<usize> = (0..self.project.tracks.len()).filter(|&i| !self.project.tracks[i].locked).collect();
            self.project.open_gap(&all, at, len);
        }
        let group = if self.clipboard.len() > 1 { self.project.new_id() } else { 0 };
        let mut last = None;
        for (ti, c, rel) in self.clipboard.clone() {
            if ti >= self.project.tracks.len() || self.project.tracks[ti].locked {
                continue;
            }
            let mut n = c;
            n.id = self.project.new_id();
            n.start = at + rel;
            if n.group != 0 {
                n.group = group;
            }
            self.project.clear_range(ti, n.start, n.end());
            last = Some(n.id);
            self.project.tracks[ti].clips.push(n);
            self.project.tracks[ti].clips.sort_by(|a, b| a.start.total_cmp(&b.start));
        }
        let _ = tracks;
        if last.is_some() {
            self.sel_clip = last;
        }
    }

    pub fn paste_attributes(&mut self) {
        let Some((_, src, _)) = self.clipboard.first().cloned() else { return };
        for id in self.sel_group() {
            if let Some(c) = self.project.clip_mut(id) {
                c.grade = src.grade.clone();
                c.opacity = src.opacity;
                c.volume = src.volume;
                let keep_speed = c.x.speed;
                let (ti, to) = (c.x.trans_in, c.x.trans_out);
                c.x = src.x.clone();
                c.x.speed = keep_speed;
                c.x.trans_in = ti;
                c.x.trans_out = to;
            }
        }
        self.status = "Attributes pasted".into();
    }

    pub fn remove_attributes(&mut self) {
        for id in self.sel_group() {
            if let Some(c) = self.project.clip_mut(id) {
                c.grade = crate::grading::Grade::default();
                c.opacity = 1.0;
                c.volume = 1.0;
                let sp = c.x.speed;
                c.x = ClipX::default();
                c.x.speed = sp;
            }
        }
        self.status = "Attributes removed".into();
    }

    /// Lift (gap stays) or Extract (ripple) the In/Out range, or the selection if no range is set.
    pub fn lift_extract(&mut self, ripple: bool) {
        if let (Some(a), Some(b)) = (self.project.in_pt, self.project.out_pt) {
            let (a, b) = (a.min(b), a.max(b));
            for ti in 0..self.project.tracks.len() {
                if self.project.tracks[ti].locked {
                    continue;
                }
                self.project.clear_range(ti, a, b);
                if ripple {
                    for c in &mut self.project.tracks[ti].clips {
                        if c.start >= b - 1e-6 {
                            c.start -= b - a;
                        }
                    }
                }
            }
        } else {
            self.delete_selected(ripple);
        }
    }

    /// Insert (`ripple`) or overwrite the selected project item at the playhead.
    pub fn insert_overwrite(&mut self, ripple: bool) {
        let Some(mid) = self.sel_media else { self.status = "Select an item in the Project panel first".into(); return };
        let Some(m) = self.project.media(mid).cloned() else { return };
        let dur = if m.duration > 0.0 { m.duration } else { 5.0 };
        let at = self.playhead;
        let kind = if m.kind.is_visual() { TrackKind::Video } else { TrackKind::Audio };
        let Some(ti) = (0..self.project.tracks.len()).find(|&i| self.project.tracks[i].kind == kind && !self.project.tracks[i].locked) else { return };
        let mut affected: Vec<usize> = vec![ti];
        if kind == TrackKind::Video && m.has_audio {
            if let Some(a) = (0..self.project.tracks.len()).find(|&i| self.project.tracks[i].kind == TrackKind::Audio && !self.project.tracks[i].locked) {
                affected.push(a);
            }
        }
        if ripple {
            let all: Vec<usize> = (0..self.project.tracks.len()).filter(|&i| !self.project.tracks[i].locked).collect();
            self.project.open_gap(&all, at, dur);
        } else {
            for &t in &affected {
                self.project.clear_range(t, at, at + dur);
            }
        }
        self.project.place_media(mid, at, Some(ti));
    }

    /// Extend Edit (E): moves the nearest edit point on the selected clip to the playhead.
    pub fn extend_edit(&mut self) {
        let Some(id) = self.sel_clip else { return };
        let t = self.playhead;
        for gid in self.project.group_ids(id) {
            let Some((ti, ci)) = self.project.find_clip(gid) else { continue };
            let c = self.project.tracks[ti].clips[ci].clone();
            if t > c.end() {
                let hi = self.project.next_start(ti, c.end(), gid).min(c.end() + room_after(&self.project, &c));
                let ne = t.min(hi);
                self.project.tracks[ti].clips[ci].duration = ne - c.start;
            } else if t < c.start {
                let lo = self.project.prev_end(ti, c.start, gid).max(c.start - room_before(&self.project, &c));
                let ns = t.max(lo);
                let k = &mut self.project.tracks[ti].clips[ci];
                k.src_in -= (c.start - ns) * c.x.speed;
                k.start = ns;
                k.duration = c.end() - ns;
            } else if t > c.start + MIN_CLIP && t < c.end() {
                if t - c.start > c.end() - t {
                    self.project.tracks[ti].clips[ci].duration = t - c.start;
                } else {
                    let k = &mut self.project.tracks[ti].clips[ci];
                    k.src_in += (t - c.start) * c.x.speed;
                    k.start = t;
                    k.duration = c.end() - t;
                }
            }
        }
    }

    pub fn add_edit_all(&mut self) {
        let t = self.playhead;
        let ids: Vec<Id> = self.project.tracks.iter().filter(|tr| !tr.locked).filter_map(|tr| tr.clips.iter().find(|c| t > c.start && t < c.end())).map(|c| c.id).collect();
        let mut done = std::collections::HashSet::new();
        for id in ids {
            if done.contains(&id) || self.project.clip(id).is_none() {
                continue;
            }
            done.extend(self.project.group_ids(id));
            self.project.split(id, t);
        }
    }

    /// Clips selected by the Track Select tools starting at `ti`/`t`.
    pub fn track_select(&self, ti: usize, t: f64, forward: bool, all_tracks: bool) -> Vec<Id> {
        let pick = |tr: &Track| -> Vec<Id> {
            tr.clips.iter().filter(|c| if forward { c.end() > t } else { c.start < t }).map(|c| c.id).collect()
        };
        if all_tracks {
            self.project.tracks.iter().filter(|tr| !tr.locked).flat_map(pick).collect()
        } else {
            pick(&self.project.tracks[ti])
        }
    }

    pub fn razor_at(&mut self, id: Id, t: f64, all_tracks: bool) {
        if all_tracks {
            let saved = self.playhead;
            self.playhead = t;
            self.add_edit_all();
            self.playhead = saved;
        } else {
            self.project.split(id, t);
        }
    }

    /// Special drags are recomputed from the pre-drag project (`committed`) every frame.
    pub fn special_drag(&mut self, d: &Drag, pt: f64, pps: f64) {
        let raw = self.snap_time(pt, &[d.primary], pps) - d.grab_dt;
        let mut base = self.committed.clone();
        let id = d.primary;
        let Some((ti, ci)) = base.find_clip(id) else { return };
        let c = base.tracks[ti].clips[ci].clone();
        let spd = c.x.speed;
        match d.mode {
            DragMode::RippleR => {
                let hi = room_after(&base, &c);
                let delta = raw.clamp(MIN_CLIP - c.duration, hi);
                for gid in base.group_ids(id) {
                    let Some((t2, c2)) = base.find_clip(gid) else { continue };
                    let end0 = base.tracks[t2].clips[c2].end();
                    base.tracks[t2].clips[c2].duration += delta;
                    for k in base.tracks[t2].clips.iter_mut().filter(|k| k.id != gid && k.start >= end0 - 1e-6) {
                        k.start = (k.start + delta).max(0.0);
                    }
                }
            }
            DragMode::RippleL => {
                let lo = -room_before(&base, &c);
                let delta = raw.clamp(lo, c.duration - MIN_CLIP);
                for gid in base.group_ids(id) {
                    let Some((t2, c2)) = base.find_clip(gid) else { continue };
                    let end0 = base.tracks[t2].clips[c2].end();
                    let k = &mut base.tracks[t2].clips[c2];
                    k.src_in += delta * spd;
                    k.duration -= delta;
                    for o in base.tracks[t2].clips.iter_mut().filter(|o| o.id != gid && o.start >= end0 - 1e-6) {
                        o.start = (o.start - delta).max(0.0);
                    }
                }
            }
            DragMode::RollR | DragMode::RollL => {
                let right_edge = d.mode == DragMode::RollR;
                let nb = base.tracks[ti].clips.iter().find(|o| {
                    o.id != id && if right_edge { (o.start - c.end()).abs() < 1e-4 } else { (o.end() - c.start).abs() < 1e-4 }
                });
                let Some(nb) = nb.cloned() else { return };
                let (a, b) = if right_edge { (c.clone(), nb) } else { (nb, c.clone()) };
                let lo = (MIN_CLIP - a.duration).max(-room_before(&base, &b));
                let hi = (b.duration - MIN_CLIP).min(room_after(&base, &a));
                let delta = if lo <= hi { raw.clamp(lo, hi) } else { 0.0 };
                if let Some(k) = base.clip_mut(a.id) {
                    k.duration += delta;
                }
                if let Some(k) = base.clip_mut(b.id) {
                    k.start += delta;
                    k.src_in += delta * b.x.speed;
                    k.duration -= delta;
                }
            }
            DragMode::Slip => {
                let delta = match limited(&base, &c) {
                    Some(md) => raw.clamp(-(md - c.src_in - c.duration * spd) / spd, c.src_in / spd),
                    None => raw,
                };
                for gid in base.group_ids(id) {
                    if let Some(k) = base.clip_mut(gid) {
                        k.src_in = (k.src_in - delta * spd).max(0.0);
                    }
                }
            }
            DragMode::Slide => {
                let prev = base.tracks[ti].clips.iter().find(|o| o.id != id && (o.end() - c.start).abs() < 1e-4).cloned();
                let next = base.tracks[ti].clips.iter().find(|o| o.id != id && (o.start - c.end()).abs() < 1e-4).cloned();
                let mut lo = -c.start;
                let mut hi = f64::INFINITY;
                if let Some(p) = &prev {
                    lo = lo.max(MIN_CLIP - p.duration);
                    hi = hi.min(room_after(&base, p));
                }
                if let Some(n) = &next {
                    hi = hi.min(n.duration - MIN_CLIP);
                    lo = lo.max(-room_before(&base, n));
                } else if let Some(n) = base.tracks[ti].clips.iter().find(|o| o.id != id && o.start >= c.end() - 1e-4) {
                    hi = hi.min(n.start - c.end());
                }
                if prev.is_none() {
                    if let Some(p) = base.tracks[ti].clips.iter().rev().find(|o| o.id != id && o.end() <= c.start + 1e-4) {
                        lo = lo.max(p.end() - c.start);
                    }
                }
                let delta = if lo <= hi { raw.clamp(lo, hi) } else { 0.0 };
                if let Some(k) = base.clip_mut(id) {
                    k.start += delta;
                }
                if let Some(p) = prev {
                    if let Some(k) = base.clip_mut(p.id) {
                        k.duration += delta;
                    }
                }
                if let Some(n) = next {
                    if let Some(k) = base.clip_mut(n.id) {
                        k.start += delta;
                        k.src_in += delta * n.x.speed;
                        k.duration -= delta;
                    }
                }
            }
            DragMode::RateR | DragMode::RateL => {
                let span = c.duration * c.x.speed;
                let right_edge = d.mode == DragMode::RateR;
                let (ns, ne) = if right_edge {
                    let hi = base.next_start(ti, c.start + MIN_CLIP, id);
                    (c.start, (c.end() + raw).clamp(c.start + MIN_CLIP, hi))
                } else {
                    let lo = base.prev_end(ti, c.end(), id);
                    ((c.start + raw).clamp(lo, c.end() - MIN_CLIP), c.end())
                };
                let nd = ne - ns;
                let new_speed = (span / nd).clamp(0.05, 20.0);
                let nd = span / new_speed;
                for gid in base.group_ids(id) {
                    if let Some(k) = base.clip_mut(gid) {
                        k.x.speed = new_speed;
                        k.duration = nd;
                        k.start = if right_edge { c.start } else { c.end() - nd };
                    }
                }
            }
            _ => return,
        }
        self.project = base;
    }
}
