use crate::model::{Id, MediaItem, MediaKind};
use std::collections::HashMap;
use std::io::Read;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};

pub const STREAM_FPS: f64 = 30.0;

pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

pub fn fit(sw: usize, sh: usize, bw: usize, bh: usize) -> (usize, usize) {
    if sw == 0 || sh == 0 {
        return (bw, bh);
    }
    let s = (bw as f64 / sw as f64).min(bh as f64 / sh as f64);
    (((sw as f64 * s).round() as usize).max(2) & !1, ((sh as f64 * s).round() as usize).max(2) & !1)
}

pub fn tool(name: &str) -> Command {
    let mut c = Command::new(name);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

pub fn ffmpeg_available() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| {
        tool("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    })
}

pub struct Probe {
    pub width: u32,
    pub height: u32,
    pub duration: f64,
    pub has_audio: bool,
    pub has_video: bool,
}

pub fn probe(path: &str) -> Option<Probe> {
    let out = tool("ffprobe")
        .args(["-v", "error", "-show_entries", "stream=codec_type,width,height:format=duration", "-of", "json", path])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let mut p = Probe { width: 0, height: 0, duration: 0.0, has_audio: false, has_video: false };
    for s in v["streams"].as_array()? {
        match s["codec_type"].as_str() {
            Some("video") if !p.has_video => {
                p.has_video = true;
                p.width = s["width"].as_u64().unwrap_or(0) as u32;
                p.height = s["height"].as_u64().unwrap_or(0) as u32;
            }
            Some("audio") => p.has_audio = true,
            _ => {}
        }
    }
    p.duration = v["format"]["duration"].as_str().and_then(|d| d.parse().ok()).unwrap_or(0.0);
    Some(p)
}

pub fn load_image_fit(path: &str, bw: usize, bh: usize) -> Option<Frame> {
    let img = image::open(path).ok()?.to_rgba8();
    let (w, h) = fit(img.width() as usize, img.height() as usize, bw, bh);
    let r = image::imageops::resize(&img, w as u32, h as u32, image::imageops::FilterType::Triangle);
    Some(Frame { w, h, rgba: r.into_raw() })
}

pub fn bars_frame(w: usize, h: usize) -> Frame {
    const TOP: [[u8; 3]; 7] = [
        [192, 192, 192],
        [192, 192, 0],
        [0, 192, 192],
        [0, 192, 0],
        [192, 0, 192],
        [192, 0, 0],
        [0, 0, 192],
    ];
    const BOT: [[u8; 3]; 7] = [
        [0, 0, 192],
        [19, 19, 19],
        [192, 0, 192],
        [19, 19, 19],
        [0, 192, 192],
        [19, 19, 19],
        [192, 192, 192],
    ];
    let mut rgba = vec![255u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let b = x * 7 / w;
            let c = if y < h * 2 / 3 {
                TOP[b]
            } else if y < h * 3 / 4 {
                BOT[b]
            } else {
                let v = ((x * 255) / w) as u8;
                [v, v, v]
            };
            let i = (y * w + x) * 4;
            rgba[i..i + 3].copy_from_slice(&c);
        }
    }
    Frame { w, h, rgba }
}

pub fn matte_frame(w: usize, h: usize, c: [u8; 3]) -> Frame {
    let mut rgba = vec![255u8; w * h * 4];
    for px in rgba.chunks_exact_mut(4) {
        px[..3].copy_from_slice(&c);
    }
    Frame { w, h, rgba }
}

/// Sequential ffmpeg raw-frame reader. Reopens on seeks.
pub struct VideoStream {
    path: String,
    w: usize,
    h: usize,
    child: Option<(Child, ChildStdout)>,
    cur_t: f64,
    buf: Vec<u8>,
}

impl VideoStream {
    pub fn new(path: &str, src_w: u32, src_h: u32, bw: usize, bh: usize) -> Self {
        let (w, h) = fit(src_w as usize, src_h as usize, bw, bh);
        Self { path: path.into(), w, h, child: None, cur_t: -1.0, buf: vec![0; w * h * 4] }
    }

    fn open(&mut self, t: f64) -> bool {
        self.close();
        let vf = format!("fps={STREAM_FPS},scale={}:{}", self.w, self.h);
        let child = tool("ffmpeg")
            .args(["-v", "error", "-ss", &format!("{t:.3}"), "-i", &self.path, "-an", "-vf", &vf])
            .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::null())
            .spawn();
        match child {
            Ok(mut c) => {
                let out = c.stdout.take().unwrap();
                self.child = Some((c, out));
                self.cur_t = t - 1.0 / STREAM_FPS;
                true
            }
            Err(_) => false,
        }
    }

    fn close(&mut self) {
        if let Some((mut c, _)) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    fn read_next(&mut self) -> bool {
        match &mut self.child {
            Some((_, out)) => {
                if out.read_exact(&mut self.buf).is_ok() {
                    self.cur_t += 1.0 / STREAM_FPS;
                    true
                } else {
                    false
                }
            }
            None => false,
        }
    }

    /// Decodes up to the frame at `t`; returns a copy of it.
    pub fn frame_at(&mut self, t: f64) -> Option<Arc<Frame>> {
        let t = t.max(0.0);
        if self.child.is_none() || t < self.cur_t - 0.02 || t > self.cur_t + 1.0 {
            if !self.open(t) {
                return None;
            }
        }
        let mut got = false;
        while self.cur_t + 0.5 / STREAM_FPS < t || !got {
            if !self.read_next() {
                self.close();
                return if got { Some(Arc::new(Frame { w: self.w, h: self.h, rgba: self.buf.clone() })) } else { None };
            }
            got = true;
        }
        Some(Arc::new(Frame { w: self.w, h: self.h, rgba: self.buf.clone() }))
    }
}

impl Drop for VideoStream {
    fn drop(&mut self) {
        self.close();
    }
}

pub fn video_thumb(path: &str, sw: u32, sh: u32, bw: usize, bh: usize) -> Option<Arc<Frame>> {
    let mut s = VideoStream::new(path, sw, sh, bw, bh);
    s.frame_at(0.5).or_else(|| s.frame_at(0.0))
}

/// Source of decoded frames for the renderer, already scaled to fit within (bw, bh).
pub trait FrameProvider {
    fn frame(&mut self, item: &MediaItem, t: f64, bw: usize, bh: usize) -> Option<Arc<Frame>>;
}

/// Caches stills (images, bars, mattes) by (id, box).
#[derive(Default)]
pub struct StillCache {
    map: HashMap<(Id, usize, usize), Option<Arc<Frame>>>,
}

impl StillCache {
    pub fn get(&mut self, item: &MediaItem, bw: usize, bh: usize) -> Option<Arc<Frame>> {
        if self.map.len() > 64 {
            self.map.clear();
        }
        self.map
            .entry((item.id, bw, bh))
            .or_insert_with(|| match &item.kind {
                MediaKind::Image => load_image_fit(&item.path, bw, bh).map(Arc::new),
                MediaKind::Bars => Some(Arc::new(bars_frame(bw, bh))),
                MediaKind::Matte(c) => Some(Arc::new(matte_frame(bw, bh, *c))),
                _ => None,
            })
            .clone()
    }

    pub fn invalidate(&mut self) {
        self.map.clear();
    }
}

struct AsyncVideo {
    tx: Sender<f64>,
    latest: Arc<Mutex<Option<Arc<Frame>>>>,
    last_req: f64,
}

/// Preview provider: video decoded on background threads, never blocking the UI.
pub struct PreviewMedia {
    stills: StillCache,
    videos: HashMap<(Id, usize, usize), AsyncVideo>,
    rev: Arc<AtomicU64>,
    ctx: eframe::egui::Context,
    pub pending: bool,
}

impl PreviewMedia {
    pub fn new(ctx: eframe::egui::Context) -> Self {
        Self {
            stills: StillCache::default(),
            videos: HashMap::new(),
            rev: Arc::new(AtomicU64::new(0)),
            ctx,
            pending: false,
        }
    }

    /// Increments whenever a background decoder produced a new frame.
    pub fn revision(&self) -> u64 {
        self.rev.load(Ordering::Relaxed)
    }

    pub fn reset_stills(&mut self) {
        self.stills.invalidate();
    }
}

impl FrameProvider for PreviewMedia {
    fn frame(&mut self, item: &MediaItem, t: f64, bw: usize, bh: usize) -> Option<Arc<Frame>> {
        if item.kind != MediaKind::Video {
            return self.stills.get(item, bw, bh);
        }
        if !ffmpeg_available() {
            return None;
        }
        if self.videos.len() > 8 {
            self.videos.clear();
        }
        let key = (item.id, bw, bh);
        let rev = self.rev.clone();
        let ctx = self.ctx.clone();
        let v = self.videos.entry(key).or_insert_with(|| {
            let (tx, rx) = channel::<f64>();
            let latest: Arc<Mutex<Option<Arc<Frame>>>> = Arc::new(Mutex::new(None));
            let l2 = latest.clone();
            let (path, sw, sh) = (item.path.clone(), item.width, item.height);
            std::thread::spawn(move || {
                let mut stream = VideoStream::new(&path, sw, sh, bw, bh);
                while let Ok(mut t) = rx.recv() {
                    while let Ok(n) = rx.try_recv() {
                        t = n;
                    }
                    if let Some(f) = stream.frame_at(t) {
                        *l2.lock().unwrap() = Some(f);
                        rev.fetch_add(1, Ordering::Relaxed);
                        ctx.request_repaint();
                    }
                }
            });
            AsyncVideo { tx, latest, last_req: -10.0 }
        });
        if (t - v.last_req).abs() > 0.5 / STREAM_FPS {
            v.last_req = t;
            let _ = v.tx.send(t);
        }
        let f = v.latest.lock().unwrap().clone();
        if f.is_none() {
            self.pending = true;
        }
        f
    }
}

/// Export provider: synchronous sequential decoding for frame-exact output.
#[derive(Default)]
pub struct ExportMedia {
    stills: StillCache,
    videos: HashMap<Id, VideoStream>,
}

impl FrameProvider for ExportMedia {
    fn frame(&mut self, item: &MediaItem, t: f64, bw: usize, bh: usize) -> Option<Arc<Frame>> {
        if item.kind != MediaKind::Video {
            return self.stills.get(item, bw, bh);
        }
        self.videos
            .entry(item.id)
            .or_insert_with(|| VideoStream::new(&item.path, item.width, item.height, bw, bh))
            .frame_at(t)
    }
}
