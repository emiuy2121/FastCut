# FastCut

A fast, native video editor written in Rust (egui/eframe) with a Premiere Pro–style dark UI, Lumetri-style color grading and an After Effects–style motion graphics workspace.

## Build & run

Requires the [Rust toolchain](https://rustup.rs) (stable, Windows MSVC).

```powershell
cargo build --release
.\target\release\fastcut.exe
```

The release profile uses `opt-level = 3`, fat LTO and a single codegen unit.

**Optional but recommended:** install [FFmpeg](https://ffmpeg.org) and put `ffmpeg`/`ffprobe` on `PATH` (`winget install Gyan.FFmpeg`). It enables video/audio import and MP4 (H.264 + AAC) export. Without it, images work and export falls back to a PNG sequence.

## Features

- **Workspaces** (top tabs): Import, Edit, Color, Graphics, Export.
- **Project panel**: bins, search, thumbnails, drag media to the timeline or double-click to append. Test bars and color mattes are built in.
- **Program/Source monitors**: scrub bar, timecode, step/play, in/out marks, preview resolution (Full, 1/2, 1/4).
- **Timeline**: 3 video + 3 audio tracks; move (across tracks), trim, razor/split, delete and ripple delete, linked A/V clips, snapping, markers, zoom, track mute/lock, waveform display, level meter.
- **Undo/redo**, project save/load (JSON), drag-and-drop file import.
- **Lumetri Color**: temperature, tint, exposure, contrast, highlights, shadows, whites, blacks, saturation, vibrance, faded film, RGB/R/G/B curves, three color wheels, presets. Applied live to the preview and export.
- **Graphics workspace** (After Effects style): text, rectangle and ellipse layers; layer timeline with expandable property rows; keyframes for position, scale, rotation and opacity with easing (linear, ease in/out, hold, overshoot, bounce); blend modes; drag layers in the viewer; animation presets (Fade, Slide, Pop, Spin…).
- **Export**: 1080p/720p/480p MP4 with mixed audio, optional In/Out range, progress and cancel.

## Shortcuts

| Key | Action |
|---|---|
| Space / K | Play / pause (J / L reverse / forward) |
| Left / Right (Shift = 5 frames) | Step frame |
| Home / End | Go to start / end |
| I / O | Mark in / out |
| M | Add marker |
| V / C | Selection / Razor tool |
| Ctrl+K | Split at playhead |
| Del / Shift+Del | Delete / ripple delete |
| Ctrl+Z / Ctrl+Y | Undo / redo |
| Ctrl+S / Ctrl+Shift+S / Ctrl+O | Save / Save as / Open |
| Ctrl+I / Ctrl+E | Import / Export |
| + / − , `\` | Zoom timeline / fit |
| Double-click a slider | Reset it |

## Limitations

- No audio playback while editing (audio is mixed at export; waveforms are illustrative).
- Video decoding goes through FFmpeg at 30 fps; compositing is CPU-based.
