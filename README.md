# FastCut

A fast, native video editor written in Rust (egui/eframe) with a Premiere Pro–style dark UI, Lumetri-style color grading and an After Effects–style motion graphics workspace.

## Build & run

Requires the [Rust toolchain](https://rustup.rs) (stable, Windows MSVC).

```powershell
cargo build --release
.\target\release\fastcut.exe
```

The release profile uses `opt-level = 3`, fat LTO and a single codegen unit.

**Required for video/audio:** install [FFmpeg](https://ffmpeg.org) and put `ffmpeg` and `ffprobe` on `PATH` (`winget install Gyan.FFmpeg`), or place both executables and their required DLLs next to `fastcut.exe`. They are not bundled. Without them, image editing works and export falls back to a PNG sequence.

## Features

- **Workspaces** (top tabs): Import, Edit, Color, Graphics, Export. In Edit and Color, use View to float the Project, Inspector and Timeline panels; close a floating panel or choose Dock all panels to restore it.
- **Project panel**: bins, search, thumbnails, drag media to the timeline or double-click to append. Test bars and color mattes are built in.
- **Program/Source monitors**: decoded source and sequence preview, scrub bar, timecode, step/play, in/out marks, preview resolution (Full by default, 1/2, 1/4) and Fit/100%/200% viewing zoom. The source monitor follows the sequence playhead.
- **Timeline**: 3 video + 3 audio tracks; move (across tracks), trim, razor/split, delete and ripple delete, linked A/V clips, snapping, markers, zoom, track mute/lock, waveform display, level meter.
- **Undo/redo**, project save/load (JSON), drag-and-drop file import.
- **Lumetri Color**: temperature, tint, exposure, contrast, highlights, shadows, whites, blacks, saturation, vibrance, faded film, RGB/R/G/B curves, three color wheels, presets. Applied live to the preview and export.
- **Graphics workspace** (After Effects style): text, rectangle and ellipse layers; layer timeline with expandable property rows; keyframes for position, scale, rotation and opacity with easing (linear, ease in/out, hold, overshoot, bounce); blend modes; drag layers in the viewer; animation presets (Fade, Slide, Pop, Spin…).
- **Export**: H.264/H.265 MP4, ProRes 422, DNxHR HQ, VP9 WebM, GIF, PNG sequence, audio-only WAV (FFmpeg), In/Out range, batch render queue, EDL (CMX3600) and simplified XML export.
- **Timeline tools** (Premiere-style palette): Selection, Track Select Fwd/Bwd, Ripple, Rolling, Rate Stretch, Razor (Shift = all tracks), Slip, Slide, Hand, Zoom, Type, Rect/Ellipse (add graphics); snapping, linked selection, track-lock as sync lock, track height presets, Alt-drag duplicate, Insert/Overwrite, Lift/Extract, Extend Edit, Add Edit (all tracks).
- **Clipboard**: copy/cut/paste, paste insert, paste attributes, remove attributes.
- **Controls tab**: speed/reverse, 14 blend modes, label colors, in/out transitions (dissolve, dip, push, slide, wipe, iris, barn doors, zoom), 18 video effects (blur, sharpen, vignette, pixelate, mirror, glow, chroma key, luma key, crop, RGB split…), Essential-Sound-style audio controls (volume, pan, fades, EQ, denoise, compressor, limiter, reverb, echo, pitch, loudness, auto-duck) rendered through FFmpeg at export.
- **Audio**: real playback (FFmpeg-rendered mix incl. effects and auto-duck), Audio Track Mixer (volume, pan, mute, solo, master).
- **Adjustment layers** (Tools menu): grade and effects applied to everything below.
- **Tools menu**: Scopes (waveform, RGB parade, vectorscope, histogram), History and Markers panels, SRT caption import/export, silence detection / removal and scene-edit detection (FFmpeg).

## Shortcuts

| Key | Action |
|---|---|
| Space / K | Play / pause (J / L reverse / forward) |
| Left / Right (Shift = 5 frames) | Step frame |
| Home / End | Go to start / end |
| I / O | Mark in / out |
| M | Add marker |
| V A Shift+A B N R C Y U P H Z T | Select, Track fwd/bwd, Ripple, Rolling, Rate, Razor, Slip, Slide, Pen, Hand, Zoom, Type |
| S | Toggle snapping |
| , / . | Insert / Overwrite |
| ; / ' | Lift / Extract |
| E | Extend edit |
| Ctrl+C / X / V, Shift+V | Copy / cut / paste, paste insert |
| Ctrl+Shift+V, Ctrl+Alt+Backspace | Paste / remove attributes |
| Ctrl+Shift+K | Add edit on all tracks |
| Ctrl+K | Split at playhead |
| Del / Shift+Del | Delete / ripple delete |
| Ctrl+Z / Ctrl+Y | Undo / redo |
| Ctrl+S / Ctrl+Shift+S / Ctrl+O | Save / Save as / Open |
| Ctrl+I / Ctrl+E | Import / Export |
| + / − , `\` | Zoom timeline / fit |
| Double-click a slider | Reset it |

## Limitations

- Audio playback is rendered through FFmpeg in 30 s windows (needs FFmpeg; startup latency depends on the mix; plays at 1x only; mixer changes apply on next play). Waveforms are illustrative.
- Video decoding goes through FFmpeg at 30 fps; compositing is CPU-based on a 16:9 canvas. Playback can drop frames and high-resolution preview can be slow. Source preview follows the sequence playhead rather than an independent source transport. Floating panels return to their original position rather than docking at arbitrary edges.
- Not implemented / placeholders: Frame.io, Team Projects, Productions, Adobe Fonts, Generative Extend, Content-Aware Fill, Roto Brush, Cinema4D renderer, Media Intelligence search, 3D camera tracker, Mocha, Dynamic Link, AAF/OMF, Morph Cut, Auto Reframe, speech transcription / filler-word detection (caption list is manual or SRT import), Enhance Speech (approximated by FFmpeg filters only at export), mixer automation.
- Also not implemented: smart bins/sub-bins, relink/project manager, proxies, interpret footage, merge clips, subclips, nesting, multicam, HSL secondary and LUT import, comparison view, masks/tracking, stabilization, time remapping curves, MOGRT-style templates, After Effects expressions engine, graph editor, 3D layers/camera/light, puppet/brush tools, and the AE render queue. The Pen tool is a status-note stub.
- Effects/transitions/blend modes are CPU-rendered, shown in preview and export; audio effects are included in the FFmpeg preview mix and export. Captions are managed in a list and are not burned in.
