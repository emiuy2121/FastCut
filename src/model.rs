use crate::anim::{Ease, Prop};
use crate::grading::Grade;
use serde::{Deserialize, Serialize};

pub type Id = u64;
pub const PROJ_W: f32 = 1920.0;
pub const PROJ_H: f32 = 1080.0;
pub const MIN_CLIP: f64 = 0.1;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum MediaKind {
    Image,
    Video,
    Audio,
    Bars,
    Matte([u8; 3]),
}

impl MediaKind {
    pub fn is_visual(&self) -> bool {
        !matches!(self, MediaKind::Audio)
    }
    pub fn is_still(&self) -> bool {
        matches!(self, MediaKind::Image | MediaKind::Bars | MediaKind::Matte(_))
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct MediaItem {
    pub id: Id,
    pub name: String,
    pub path: String,
    pub kind: MediaKind,
    /// Seconds; for stills this is the default clip length.
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub has_audio: bool,
    pub bin: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum TrackKind {
    Video,
    Audio,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Track {
    pub name: String,
    pub kind: TrackKind,
    pub muted: bool,
    pub locked: bool,
    pub clips: Vec<Clip>,
    #[serde(default = "one_f32")]
    pub gain: f32,
    #[serde(default)]
    pub pan: f32,
    #[serde(default)]
    pub solo: bool,
}

fn one_f32() -> f32 {
    1.0
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Blend {
    #[default]
    Normal,
    Add,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    Difference,
    SoftLight,
    HardLight,
    ColorDodge,
    ColorBurn,
    Subtract,
    Exclusion,
}

impl Blend {
    pub const ALL: [Blend; 14] = [
        Blend::Normal, Blend::Add, Blend::Multiply, Blend::Screen, Blend::Overlay, Blend::Darken, Blend::Lighten,
        Blend::Difference, Blend::SoftLight, Blend::HardLight, Blend::ColorDodge, Blend::ColorBurn, Blend::Subtract, Blend::Exclusion,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Blend::Normal => "Normal",
            Blend::Add => "Add",
            Blend::Multiply => "Multiply",
            Blend::Screen => "Screen",
            Blend::Overlay => "Overlay",
            Blend::Darken => "Darken",
            Blend::Lighten => "Lighten",
            Blend::Difference => "Difference",
            Blend::SoftLight => "Soft Light",
            Blend::HardLight => "Hard Light",
            Blend::ColorDodge => "Color Dodge",
            Blend::ColorBurn => "Color Burn",
            Blend::Subtract => "Subtract",
            Blend::Exclusion => "Exclusion",
        }
    }
    /// Blend backdrop `d` and source `s` (both 0..1).
    pub fn mix(self, d: f32, s: f32) -> f32 {
        match self {
            Blend::Normal => s,
            Blend::Add => (d + s).min(1.0),
            Blend::Multiply => d * s,
            Blend::Screen => 1.0 - (1.0 - d) * (1.0 - s),
            Blend::Overlay => if d < 0.5 { 2.0 * d * s } else { 1.0 - 2.0 * (1.0 - d) * (1.0 - s) },
            Blend::Darken => d.min(s),
            Blend::Lighten => d.max(s),
            Blend::Difference => (d - s).abs(),
            Blend::SoftLight => (1.0 - 2.0 * s) * d * d + 2.0 * s * d,
            Blend::HardLight => if s < 0.5 { 2.0 * d * s } else { 1.0 - 2.0 * (1.0 - d) * (1.0 - s) },
            Blend::ColorDodge => if s >= 1.0 { 1.0 } else { (d / (1.0 - s)).min(1.0) },
            Blend::ColorBurn => if s <= 0.0 { 0.0 } else { 1.0 - ((1.0 - d) / s).min(1.0) },
            Blend::Subtract => (d - s).max(0.0),
            Blend::Exclusion => d + s - 2.0 * d * s,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum LayerKind {
    Text { text: String, size: f32, color: [u8; 3], bold: bool },
    Rect { w: f32, h: f32, radius: f32, color: [u8; 3] },
    Ellipse { w: f32, h: f32, color: [u8; 3] },
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Layer {
    pub id: Id,
    pub name: String,
    pub kind: LayerKind,
    pub visible: bool,
    pub in_t: f32,
    pub out_t: f32,
    pub blend: Blend,
    pub pos_x: Prop,
    pub pos_y: Prop,
    pub scale: Prop,    // percent
    pub rotation: Prop, // degrees
    pub opacity: Prop,  // percent
    pub expanded: bool,
}

pub const PROP_NAMES: [&str; 5] = ["Position X", "Position Y", "Scale", "Rotation", "Opacity"];

impl Layer {
    pub fn new(id: Id, name: &str, kind: LayerKind, dur: f32) -> Self {
        Self {
            id,
            name: name.to_string(),
            kind,
            visible: true,
            in_t: 0.0,
            out_t: dur,
            blend: Blend::Normal,
            pos_x: Prop::new(PROJ_W / 2.0),
            pos_y: Prop::new(PROJ_H / 2.0),
            scale: Prop::new(100.0),
            rotation: Prop::new(0.0),
            opacity: Prop::new(100.0),
            expanded: true,
        }
    }

    pub fn prop(&self, i: usize) -> &Prop {
        match i {
            0 => &self.pos_x,
            1 => &self.pos_y,
            2 => &self.scale,
            3 => &self.rotation,
            _ => &self.opacity,
        }
    }

    pub fn prop_mut(&mut self, i: usize) -> &mut Prop {
        match i {
            0 => &mut self.pos_x,
            1 => &mut self.pos_y,
            2 => &mut self.scale,
            3 => &mut self.rotation,
            _ => &mut self.opacity,
        }
    }

    pub fn shift(&mut self, dt: f32) {
        self.in_t += dt;
        self.out_t += dt;
        for i in 0..5 {
            for k in &mut self.prop_mut(i).keys {
                k.t += dt;
            }
        }
    }

    pub fn active(&self, t: f32) -> bool {
        self.visible && t >= self.in_t && t < self.out_t
    }

    pub fn color(&self) -> [u8; 3] {
        match &self.kind {
            LayerKind::Text { color, .. } | LayerKind::Rect { color, .. } | LayerKind::Ellipse { color, .. } => *color,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
pub struct Comp {
    pub layers: Vec<Layer>, // index 0 is the bottom-most layer
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum ClipKind {
    Media(Id),
    Graphics(Comp),
}

/// Per-clip effects (applied in order after grading).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Fx {
    Blur(f32),
    Sharpen(f32),
    Vignette(f32),
    Invert,
    Mono,
    Sepia(f32),
    Pixelate(f32),
    MirrorH,
    FlipV,
    Posterize(f32),
    Noise(f32),
    Glow(f32),
    EdgeDetect,
    ChromaKey { color: [u8; 3], tol: f32 },
    LumaKey { thresh: f32 },
    Crop(f32),
    Wave(f32),
    RgbSplit(f32),
}

impl Fx {
    pub fn label(&self) -> &'static str {
        match self {
            Fx::Blur(_) => "Gaussian Blur",
            Fx::Sharpen(_) => "Sharpen",
            Fx::Vignette(_) => "Vignette",
            Fx::Invert => "Invert",
            Fx::Mono => "Black & White",
            Fx::Sepia(_) => "Tint (Sepia)",
            Fx::Pixelate(_) => "Mosaic",
            Fx::MirrorH => "Mirror",
            Fx::FlipV => "Vertical Flip",
            Fx::Posterize(_) => "Posterize",
            Fx::Noise(_) => "Noise",
            Fx::Glow(_) => "Glow",
            Fx::EdgeDetect => "Find Edges",
            Fx::ChromaKey { .. } => "Chroma Key (Ultra Key)",
            Fx::LumaKey { .. } => "Luma Key",
            Fx::Crop(_) => "Crop",
            Fx::Wave(_) => "Wave Warp",
            Fx::RgbSplit(_) => "RGB Split",
        }
    }
    pub fn library() -> Vec<Fx> {
        vec![
            Fx::Blur(8.0),
            Fx::Sharpen(1.0),
            Fx::Vignette(0.5),
            Fx::Invert,
            Fx::Mono,
            Fx::Sepia(0.8),
            Fx::Pixelate(16.0),
            Fx::MirrorH,
            Fx::FlipV,
            Fx::Posterize(4.0),
            Fx::Noise(0.2),
            Fx::Glow(0.6),
            Fx::EdgeDetect,
            Fx::ChromaKey { color: [0, 255, 0], tol: 0.35 },
            Fx::LumaKey { thresh: 0.2 },
            Fx::Crop(0.1),
            Fx::Wave(10.0),
            Fx::RgbSplit(6.0),
        ]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Trans {
    Dissolve,
    DipBlack,
    DipWhite,
    PushLeft,
    SlideLeft,
    WipeLeft,
    WipeDown,
    Iris,
    BarnDoors,
    ZoomIn,
}

impl Trans {
    pub const ALL: [Trans; 10] = [
        Trans::Dissolve,
        Trans::DipBlack,
        Trans::DipWhite,
        Trans::PushLeft,
        Trans::SlideLeft,
        Trans::WipeLeft,
        Trans::WipeDown,
        Trans::Iris,
        Trans::BarnDoors,
        Trans::ZoomIn,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Trans::Dissolve => "Cross Dissolve",
            Trans::DipBlack => "Dip to Black",
            Trans::DipWhite => "Dip to White",
            Trans::PushLeft => "Push",
            Trans::SlideLeft => "Slide",
            Trans::WipeLeft => "Wipe",
            Trans::WipeDown => "Wipe Down",
            Trans::Iris => "Iris Round",
            Trans::BarnDoors => "Barn Doors",
            Trans::ZoomIn => "Cross Zoom",
        }
    }
}

/// Audio-side processing, applied at playback (gain/pan/fades) and export (full chain).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct AudioFx {
    pub pan: f32,
    pub fade_in: f32,
    pub fade_out: f32,
    pub highpass: f32, // Hz, 0 = off
    pub lowpass: f32,  // Hz, 0 = off
    pub bass: f32,     // dB
    pub treble: f32,   // dB
    pub compress: bool,
    pub limiter: bool,
    pub denoise: bool,
    pub reverb: f32,
    pub echo: f32,
    pub pitch: f32, // semitones
    pub loudnorm: bool,
    pub duck: bool,
}

impl Default for AudioFx {
    fn default() -> Self {
        Self { pan: 0.0, fade_in: 0.0, fade_out: 0.0, highpass: 0.0, lowpass: 0.0, bass: 0.0, treble: 0.0, compress: false, limiter: false, denoise: false, reverb: 0.0, echo: 0.0, pitch: 0.0, loudnorm: false, duck: false }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ClipX {
    pub speed: f64,
    pub blend: Blend,
    pub fx: Vec<Fx>,
    pub trans_in: Option<(Trans, f64)>,
    pub trans_out: Option<(Trans, f64)>,
    pub label: u8,
    pub reverse: bool,
    pub audio: AudioFx,
    #[serde(default)]
    pub adjustment: bool,
}

impl Default for ClipX {
    fn default() -> Self {
        Self { speed: 1.0, blend: Blend::Normal, fx: vec![], trans_in: None, trans_out: None, label: 0, reverse: false, audio: AudioFx::default(), adjustment: false }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Clip {
    #[serde(default)]
    pub x: ClipX,
    pub id: Id,
    /// Clips with the same non-zero group move/split/delete together (linked A/V).
    pub group: Id,
    pub name: String,
    pub kind: ClipKind,
    pub start: f64,
    pub duration: f64,
    pub src_in: f64,
    pub opacity: f32,
    pub volume: f32,
    pub grade: Grade,
}

impl Clip {
    pub fn end(&self) -> f64 {
        self.start + self.duration
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    pub fps: f64,
    pub tracks: Vec<Track>,
    pub media: Vec<MediaItem>,
    pub markers: Vec<f64>,
    pub in_pt: Option<f64>,
    pub out_pt: Option<f64>,
    pub next_id: Id,
    #[serde(default)]
    pub captions: Vec<(f64, f64, String)>,
}

impl Project {
    pub fn empty() -> Self {
        let mut tracks = Vec::new();
        for i in 1..=3 {
            tracks.push(Track { name: format!("V{i}"), kind: TrackKind::Video, muted: false, locked: false, clips: vec![], gain: 1.0, pan: 0.0, solo: false });
        }
        for i in 1..=3 {
            tracks.push(Track { name: format!("A{i}"), kind: TrackKind::Audio, muted: false, locked: false, clips: vec![], gain: 1.0, pan: 0.0, solo: false });
        }
        Self {
            name: "Untitled".into(),
            fps: 30.0,
            tracks,
            media: Vec::new(),
            markers: Vec::new(),
            in_pt: None,
            out_pt: None,
            next_id: 1,
            captions: Vec::new(),
        }
    }

    /// Starter project so the app is immediately demonstrable without any media.
    pub fn sample() -> Self {
        let mut p = Project::empty();
        p.name = "Sample Sequence".into();
        let bars = p.add_generated("Color Bars", MediaKind::Bars, 8.0);
        let matte = p.add_generated("Dark Matte", MediaKind::Matte([24, 28, 44]), 8.0);
        let c1 = p.new_clip_for_media(bars, 0.0, 4.0);
        let c2 = p.new_clip_for_media(matte, 4.0, 4.0);
        p.tracks[0].clips.push(c1);
        p.tracks[0].clips.push(c2);
        let mut comp = Comp::default();
        let t = p.new_id();
        let mut title = Layer::new(
            t,
            "FASTCUT",
            LayerKind::Text { text: "FASTCUT".into(), size: 160.0, color: [255, 255, 255], bold: true },
            6.0,
        );
        title.opacity.set_key(0.0, 0.0, Ease::EaseOut);
        title.opacity.set_key(0.8, 100.0, Ease::Linear);
        title.scale.set_key(0.0, 70.0, Ease::Overshoot);
        title.scale.set_key(1.0, 100.0, Ease::Linear);
        comp.layers.push(title);
        let b = p.new_id();
        let mut bar = Layer::new(b, "Accent Bar", LayerKind::Rect { w: 700.0, h: 14.0, radius: 7.0, color: [45, 140, 235] }, 6.0);
        bar.pos_y.value = PROJ_H / 2.0 + 120.0;
        bar.scale.set_key(0.4, 0.0, Ease::EaseOut);
        bar.scale.set_key(1.4, 100.0, Ease::Linear);
        comp.layers.push(bar);
        let id = p.new_id();
        p.tracks[2].clips.push(Clip {
            id,
            group: 0,
            name: "Title".into(),
            kind: ClipKind::Graphics(comp),
            start: 0.5,
            duration: 6.0,
            src_in: 0.0,
            opacity: 1.0,
            volume: 1.0,
            grade: Grade::default(),
            x: ClipX::default(),
        });
        p
    }

    pub fn new_id(&mut self) -> Id {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn add_generated(&mut self, name: &str, kind: MediaKind, duration: f64) -> Id {
        let id = self.new_id();
        self.media.push(MediaItem {
            id,
            name: name.into(),
            path: String::new(),
            kind,
            duration,
            width: 1920,
            height: 1080,
            has_audio: false,
            bin: "Generated".into(),
        });
        id
    }

    pub fn media(&self, id: Id) -> Option<&MediaItem> {
        self.media.iter().find(|m| m.id == id)
    }

    pub fn new_clip_for_media(&mut self, media: Id, start: f64, duration: f64) -> Clip {
        let name = self.media(media).map(|m| m.name.clone()).unwrap_or_default();
        Clip {
            id: self.new_id(),
            group: 0,
            name,
            kind: ClipKind::Media(media),
            start,
            duration,
            src_in: 0.0,
            opacity: 1.0,
            volume: 1.0,
            grade: Grade::default(),
            x: ClipX::default(),
        }
    }

    pub fn end_time(&self) -> f64 {
        self.tracks.iter().flat_map(|t| t.clips.iter()).map(Clip::end).fold(0.0, f64::max)
    }

    pub fn find_clip(&self, id: Id) -> Option<(usize, usize)> {
        for (ti, t) in self.tracks.iter().enumerate() {
            if let Some(ci) = t.clips.iter().position(|c| c.id == id) {
                return Some((ti, ci));
            }
        }
        None
    }

    pub fn clip(&self, id: Id) -> Option<&Clip> {
        self.find_clip(id).map(|(t, c)| &self.tracks[t].clips[c])
    }

    pub fn clip_mut(&mut self, id: Id) -> Option<&mut Clip> {
        self.find_clip(id).map(|(t, c)| &mut self.tracks[t].clips[c])
    }

    pub fn group_ids(&self, id: Id) -> Vec<Id> {
        match self.clip(id) {
            Some(c) if c.group != 0 => self
                .tracks
                .iter()
                .flat_map(|t| t.clips.iter())
                .filter(|x| x.group == c.group)
                .map(|x| x.id)
                .collect(),
            Some(c) => vec![c.id],
            None => vec![],
        }
    }

    /// True if [start, start+dur) is free on `track`, ignoring clips in `ignore`.
    pub fn fits(&self, track: usize, start: f64, dur: f64, ignore: &[Id]) -> bool {
        if start < -1e-9 {
            return false;
        }
        self.tracks[track]
            .clips
            .iter()
            .filter(|c| !ignore.contains(&c.id))
            .all(|c| start + dur <= c.start + 1e-6 || start >= c.end() - 1e-6)
    }

    /// Latest end among clips on `track` that start before `t` (used to clamp trims).
    pub fn prev_end(&self, track: usize, t: f64, ignore: Id) -> f64 {
        self.tracks[track]
            .clips
            .iter()
            .filter(|c| c.id != ignore && c.end() <= t + 1e-6)
            .map(Clip::end)
            .fold(0.0, f64::max)
    }

    pub fn next_start(&self, track: usize, t: f64, ignore: Id) -> f64 {
        self.tracks[track]
            .clips
            .iter()
            .filter(|c| c.id != ignore && c.start >= t - 1e-6)
            .map(|c| c.start)
            .fold(f64::INFINITY, f64::min)
    }

    /// Adds a media item to the timeline at `at`, on the first free matching track.
    /// Video with audio also adds a linked audio clip. Returns the primary clip id.
    pub fn place_media(&mut self, media: Id, at: f64, preferred_track: Option<usize>) -> Option<Id> {
        let m = self.media(media)?.clone();
        let dur = if m.duration > 0.0 { m.duration } else { 5.0 };
        let visual = m.kind.is_visual();
        let kind = if visual { TrackKind::Video } else { TrackKind::Audio };
        let mut candidates: Vec<usize> = (0..self.tracks.len()).filter(|&i| self.tracks[i].kind == kind && !self.tracks[i].locked).collect();
        if let Some(p) = preferred_track {
            if candidates.contains(&p) {
                candidates.retain(|&i| i != p);
                candidates.insert(0, p);
            }
        }
        let ti = candidates.into_iter().find(|&i| self.fits(i, at, dur, &[]))?;
        let mut clip = self.new_clip_for_media(media, at, dur);
        let primary = clip.id;
        if visual && m.kind == MediaKind::Video && m.has_audio {
            let group = self.new_id();
            clip.group = group;
            let ai = (0..self.tracks.len())
                .find(|&i| self.tracks[i].kind == TrackKind::Audio && !self.tracks[i].locked && self.fits(i, at, dur, &[]));
            if let Some(ai) = ai {
                let mut a = self.new_clip_for_media(media, at, dur);
                a.group = group;
                self.tracks[ai].clips.push(a);
                self.tracks[ai].clips.sort_by(|x, y| x.start.total_cmp(&y.start));
            } else {
                clip.group = 0;
            }
        }
        self.tracks[ti].clips.push(clip);
        self.tracks[ti].clips.sort_by(|x, y| x.start.total_cmp(&y.start));
        Some(primary)
    }

    pub fn add_graphics_clip(&mut self, comp: Comp, name: &str, at: f64, dur: f64) -> Option<Id> {
        let ti = (0..self.tracks.len()).rev().find(|&i| {
            self.tracks[i].kind == TrackKind::Video && !self.tracks[i].locked && self.fits(i, at, dur, &[])
        })?;
        let id = self.new_id();
        self.tracks[ti].clips.push(Clip {
            id,
            group: 0,
            name: name.into(),
            kind: ClipKind::Graphics(comp),
            start: at,
            duration: dur,
            src_in: 0.0,
            opacity: 1.0,
            volume: 1.0,
            grade: Grade::default(),
            x: ClipX::default(),
        });
        self.tracks[ti].clips.sort_by(|x, y| x.start.total_cmp(&y.start));
        Some(id)
    }

    /// Splits the clip (and linked clips) at `t`. Returns the new right-hand clip id.
    pub fn split(&mut self, id: Id, t: f64) -> Option<Id> {
        let ids = self.group_ids(id);
        let new_group = if ids.len() > 1 { self.new_id() } else { 0 };
        let mut result = None;
        for cid in ids {
            let (ti, ci) = self.find_clip(cid)?;
            let c = &self.tracks[ti].clips[ci];
            if t <= c.start + MIN_CLIP || t >= c.end() - MIN_CLIP {
                continue;
            }
            let off = t - c.start;
            let mut right = c.clone();
            right.id = self.next_id;
            self.next_id += 1;
            right.start = t;
            right.duration = c.duration - off;
            right.src_in = c.src_in + off;
            if right.group != 0 {
                right.group = new_group;
            }
            if let ClipKind::Graphics(comp) = &mut right.kind {
                for l in &mut comp.layers {
                    l.shift(-(off as f32));
                }
            }
            self.tracks[ti].clips[ci].duration = off;
            if cid == id {
                result = Some(right.id);
            }
            self.tracks[ti].clips.insert(ci + 1, right);
        }
        result
    }

    pub fn delete_clips(&mut self, ids: &[Id], ripple: bool) {
        for t in &mut self.tracks {
            let mut removed = 0.0;
            let mut cut_start = f64::INFINITY;
            t.clips.retain(|c| {
                if ids.contains(&c.id) {
                    removed += c.duration;
                    cut_start = cut_start.min(c.start);
                    false
                } else {
                    true
                }
            });
            if ripple && removed > 0.0 {
                for c in &mut t.clips {
                    if c.start >= cut_start {
                        c.start = (c.start - removed).max(0.0);
                    }
                }
            }
        }
    }

    pub fn clip_at(&self, track: usize, t: f64) -> Option<&Clip> {
        self.tracks[track].clips.iter().find(|c| t >= c.start && t < c.end())
    }

    pub fn topmost_clip_at(&self, t: f64) -> Option<&Clip> {
        (0..self.tracks.len())
            .rev()
            .filter(|&i| self.tracks[i].kind == TrackKind::Video)
            .find_map(|i| self.clip_at(i, t))
    }

    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        let s = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, s).map_err(|e| e.to_string())
    }

    pub fn load(path: &std::path::Path) -> Result<Project, String> {
        let s = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str(&s).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_range_and_open_gap() {
        let mut p = Project::sample();
        let end = p.tracks[0].clips.last().map(|c| c.end()).unwrap();
        p.clear_range(0, 1.0, 2.0);
        assert!(p.clip_at(0, 1.5).is_none());
        assert!(p.clip_at(0, 0.5).is_some());
        p.open_gap(&[0], 0.5, 1.0);
        let e2 = p.tracks[0].clips.iter().map(|c| c.end()).fold(0.0, f64::max);
        assert!(e2 >= end);
    }

    #[test]
    fn split_preserves_total_and_src_in() {
        let mut p = Project::sample();
        let id = p.tracks[0].clips[0].id;
        let right = p.split(id, 1.5).unwrap();
        let l = p.clip(id).unwrap();
        let r = p.clip(right).unwrap();
        assert!((l.duration - 1.5).abs() < 1e-9);
        assert!((r.start - 1.5).abs() < 1e-9 && (r.duration - 2.5).abs() < 1e-9);
        assert!((r.src_in - 1.5).abs() < 1e-9);
    }

    #[test]
    fn split_graphics_shifts_keys() {
        let mut p = Project::sample();
        let id = p.tracks[2].clips[0].id;
        let right = p.split(id, 2.5).unwrap();
        let r = p.clip(right).unwrap();
        if let ClipKind::Graphics(c) = &r.kind {
            assert!((c.layers[0].out_t - 4.0).abs() < 1e-5);
        } else {
            panic!()
        }
    }

    #[test]
    fn ripple_delete_closes_gap() {
        let mut p = Project::sample();
        let first = p.tracks[0].clips[0].id;
        p.delete_clips(&[first], true);
        assert!((p.tracks[0].clips[0].start - 0.0).abs() < 1e-9);
    }

    #[test]
    fn fits_detects_overlap() {
        let p = Project::sample();
        assert!(!p.fits(0, 3.0, 2.0, &[]));
        assert!(p.fits(0, 8.0, 2.0, &[]));
    }

    #[test]
    fn project_roundtrips_json() {
        let p = Project::sample();
        let s = serde_json::to_string(&p).unwrap();
        let q: Project = serde_json::from_str(&s).unwrap();
        assert_eq!(p, q);
    }
}
