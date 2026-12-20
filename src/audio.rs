//! Real audio playback: the audio mix for the next 30 s is rendered with ffmpeg
//! (same filter graph as export, incl. effects/ducking/track mixer) and played via rodio.
use crate::app::{App, Msg};
use crate::{export, media};
use rodio::{buffer::SamplesBuffer, OutputStream, OutputStreamHandle, Sink, Source};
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
    pub(crate) fn stop(&mut self) {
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
            let result = build_audio(&project, t0, t1);
            let _ = tx.send(Msg::AudioReady(gen, t0, result));
        });
    }

    pub fn on_audio_ready(&mut self, gen: u64, t0: f64, result: Result<Option<Vec<u8>>, String>) {
        if gen != self.audio.gen || !self.audio.requested || !self.playing {
            return;
        }
        self.audio.requested = false;
        self.audio.active = true;
        let offset = (self.playhead - t0).max(0.0);
        self.audio.t0 = t0;
        self.audio.started = Instant::now() - Duration::from_secs_f64(offset);
        let bytes = match result {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return,
            Err(error) => {
                self.status = format!("Audio preview: {error}");
                return;
            }
        };
        if self.audio.stream.is_none() {
            match OutputStream::try_default() {
                Ok(stream) => self.audio.stream = Some(stream),
                Err(error) => {
                    self.status = format!("Audio output unavailable: {error}");
                    return;
                }
            }
        }
        let Some((_, handle)) = &self.audio.stream else {
            return;
        };
        let samples: Vec<i16> = bytes.chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]])).collect();
        match Sink::try_new(handle) {
            Ok(sink) => {
                sink.set_volume(self.audio.master);
                sink.append(SamplesBuffer::new(2, 44_100, samples).skip_duration(Duration::from_secs_f64(offset)));
                self.audio.sink = Some(sink);
            }
            Err(error) => self.status = format!("Audio output unavailable: {error}"),
        }
    }
}

fn build_audio(project: &crate::model::Project, t0: f64, t1: f64) -> Result<Option<Vec<u8>>, String> {
    let Some((args, graph)) = export::build_audio(project, t0, t1, 0) else { return Ok(None) };
    let out = media::tool("ffmpeg")
        .args(["-y", "-loglevel", "error"])
        .args(&args)
        .args(["-filter_complex", &graph, "-map", "[aout]", "-ar", "44100", "-ac", "2", "-c:a", "pcm_s16le", "-f", "s16le", "-"])
        .output()
        .map_err(|error| error.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    Ok(Some(out.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MediaItem, MediaKind, Project};

    #[test]
    fn ffmpeg_audio_mix_produces_playable_pcm() {
        if !media::ffmpeg_available() {
            return;
        }
        let path = std::env::temp_dir().join(format!("fastcut-audio-test-{}.wav", std::process::id()));
        let result = media::tool("ffmpeg")
            .args(["-y", "-v", "error", "-f", "lavfi", "-i", "sine=frequency=440:duration=1"])
            .arg(&path).output().expect("run ffmpeg");
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        let mut project = Project::empty();
        let id = project.new_id();
        project.media.push(MediaItem {
            id, name: "test".into(), path: path.to_string_lossy().into_owned(), kind: MediaKind::Audio,
            duration: 1.0, width: 0, height: 0, has_audio: true, bin: "test".into(),
        });
        project.place_media(id, 0.0, None).expect("place audio");
        let bytes = build_audio(&project, 0.0, 1.0).expect("render audio").expect("audio exists");
        let samples: Vec<i16> = bytes.chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]])).collect();
        assert_eq!(samples.len(), 44_100 * 2);
        let mut source = SamplesBuffer::new(2, 44_100, samples);
        assert!(source.any(|sample| sample != 0), "mix should contain audible samples");
        std::fs::remove_file(path).expect("remove test fixture");
    }
}
