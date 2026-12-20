//! Real audio playback: the audio mix for the next 30 s is rendered with ffmpeg
//! (same filter graph as export, incl. effects/ducking/track mixer) and played via rodio.
use crate::app::{App, Msg};
use crate::{export, media};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const WINDOW: f64 = 30.0;

pub struct Audio {
    stream: Option<(OutputStream, OutputStreamHandle)>,
    sink: Option<Sink>,
    pub gen: u64,
    requested: bool,
    active: bool,
    t0: f64,
    started: Instant,
    pub enabled: bool,
    pub master: f32,
}

impl Default for Audio {
    fn default() -> Self {
        Self { stream: None, sink: None, gen: 0, requested: false, active: false, t0: 0.0, started: Instant::now(), enabled: true, master: 1.0 }
    }
}

impl Audio {
    fn stop(&mut self) {
        if let Some(s) = self.sink.take() {
            s.stop();
        }
        self.gen += 1;
        self.requested = false;
        self.active = false;
    }
}

impl App {
    /// Called every frame; starts/stops/re-syncs audio with the playhead.
    pub fn audio_sync(&mut self) {
        let want = self.playing && (self.speed - 1.0).abs() < 1e-6 && self.audio.enabled && media::ffmpeg_available();
        if !want {
            if self.audio.active || self.audio.requested {
                self.audio.stop();
            }
            return;
        }
        if self.audio.requested {
            return;
        }
        if self.audio.active {
            let expected = self.audio.t0 + self.audio.started.elapsed().as_secs_f64();
            if (self.playhead - expected).abs() < 0.3 && expected < self.audio.t0 + WINDOW - 1.0 {
                if let Some(s) = &self.audio.sink {
                    s.set_volume(self.audio.master);
                }
                return;
            }
            self.audio.stop();
        }
        self.audio.gen += 1;
        self.audio.requested = true;
        let (gen, t0) = (self.audio.gen, self.playhead);
        let project = self.project.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let t1 = (t0 + WINDOW).min(project.end_time().max(t0 + 0.1));
            let path = build_audio_file(&project, t0, t1, gen);
            let _ = tx.send(Msg::AudioReady(gen, t0, path));
        });
    }

    pub fn on_audio_ready(&mut self, gen: u64, t0: f64, path: Option<PathBuf>) {
        if gen != self.audio.gen || !self.audio.requested {
            if let Some(p) = path {
                let _ = std::fs::remove_file(p);
            }
            return;
        }
        self.audio.requested = false;
        self.audio.active = true;
        let offset = (self.playhead - t0).max(0.0);
        self.audio.t0 = t0;
        self.audio.started = Instant::now() - Duration::from_secs_f64(offset);
        let Some(path) = path else { return };
        if self.audio.stream.is_none() {
            self.audio.stream = OutputStream::try_default().ok();
        }
        let Some((_, handle)) = &self.audio.stream else {
            let _ = std::fs::remove_file(path);
            return;
        };
        if let (Ok(sink), Ok(file)) = (Sink::try_new(handle), std::fs::File::open(&path)) {
            if let Ok(dec) = Decoder::new(std::io::BufReader::new(file)) {
                sink.set_volume(self.audio.master);
                sink.append(dec.skip_duration(Duration::from_secs_f64(offset)));
                self.audio.sink = Some(sink);
            }
        }
        let _ = std::fs::remove_file(path);
    }
}

fn build_audio_file(project: &crate::model::Project, t0: f64, t1: f64, gen: u64) -> Option<PathBuf> {
    let (args, graph) = export::build_audio(project, t0, t1, 0)?;
    let out = std::env::temp_dir().join(format!("fastcut_audio_{}_{gen}.wav", std::process::id()));
    let ok = media::tool("ffmpeg")
        .args(["-y", "-loglevel", "error"])
        .args(&args)
        .args(["-filter_complex", &graph, "-map", "[aout]", "-ar", "44100", "-ac", "2", "-c:a", "pcm_s16le"])
        .arg(&out)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    ok.then_some(out)
}
