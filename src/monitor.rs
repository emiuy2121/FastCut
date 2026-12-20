use crate::app::App;
use crate::media::{self, FrameProvider, STREAM_FPS};
use crate::model::MediaKind;
use crate::ui_kit::*;
use eframe::egui::{self, vec2, Align2, Color32, FontId, Rect, Sense, Stroke};

impl App {
    pub fn monitor_ui(&mut self, ui: &mut egui::Ui, tabs: bool) {
        if tabs {
            ui.horizontal(|ui| {
                let src_name = self
                    .sel_media
                    .and_then(|id| self.project.media(id))
                    .map(|m| m.name.clone())
                    .unwrap_or_else(|| "(none)".into());
                for (is_src, label) in [(true, format!("Source: {src_name}")), (false, format!("Program: {}", self.project.name))] {
                    let sel = self.source_tab == is_src;
                    let r = ui.add(egui::Button::new(egui::RichText::new(label).color(if sel { Color32::WHITE } else { TEXT_DIM })).frame(false));
                    if sel {
                        ui.painter().line_segment([r.rect.left_bottom(), r.rect.right_bottom()], Stroke::new(2.0, ACCENT));
                    }
                    if r.clicked() {
                        self.source_tab = is_src;
                    }
                }
            });
        }
        let ctrl_h = 78.0;
        let avail = ui.available_size();
        let (area, _) = ui.allocate_exact_size(vec2(avail.x, (avail.y - ctrl_h).max(60.0)), Sense::hover());
        ui.painter().rect_filled(area, 0.0, Color32::from_rgb(18, 18, 18));
        let view = fit_rect(area.shrink(8.0));
        if self.source_tab {
            self.draw_source(ui, area.shrink(8.0));
        } else {
            self.draw_program(ui, area.shrink(8.0), view);
        }
        self.transport_bar(ui);
    }

    fn draw_program(&mut self, ui: &mut egui::Ui, area: Rect, fit: Rect) {
        if let Some(t) = &self.tex {
            let pixels = t.resolution_vec2() / ui.ctx().pixels_per_point();
            let size = match self.preview_zoom {
                1 => pixels,
                2 => pixels * 2.0,
                _ => fit.size(),
            };
            let view = Rect::from_center_size(area.center(), size);
            ui.painter().with_clip_rect(area).image(t.id(), view, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
        if !media::ffmpeg_available() && self.project.tracks.iter().flat_map(|t| &t.clips).any(|clip| {
            matches!(clip.kind, crate::model::ClipKind::Media(id) if self.project.media(id).is_some_and(|m| m.kind == MediaKind::Video))
        }) {
            ui.painter().text(area.center(), Align2::CENTER_CENTER, "Video preview requires FFmpeg and FFprobe on PATH\nor beside FastCut.exe", FontId::proportional(15.0), Color32::WHITE);
        } else if let Some(error) = &self.media.error {
            ui.painter().text(area.center(), Align2::CENTER_CENTER, error, FontId::proportional(14.0), Color32::WHITE);
        }
    }

    fn draw_source(&mut self, ui: &mut egui::Ui, area: Rect) {
        let view = fit_rect(area);
        ui.painter().rect_filled(view, 0.0, Color32::BLACK);
        if let Some(m) = self.sel_media.and_then(|id| self.project.media(id)) {
            let t = self.playhead.clamp(0.0, (m.duration - 1.0 / STREAM_FPS).max(0.0));
            let (w, h) = ((m.width as usize).max(2), (m.height as usize).max(2));
            let frame = self.media.frame(m, t, w, h);
            let key = (m.id, (t * STREAM_FPS).round() as i64, self.media.revision());
            if let Some(frame) = frame {
                if self.source_rendered != Some(key) {
                    let image = egui::ColorImage::from_rgba_unmultiplied([frame.w, frame.h], &frame.rgba);
                    match &mut self.source_tex {
                        Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
                        None => self.source_tex = Some(ui.ctx().load_texture("source", image, egui::TextureOptions::LINEAR)),
                    }
                    self.source_rendered = Some(key);
                }
            }
            if let Some(texture) = self.source_tex.as_ref().filter(|_| self.source_rendered.is_some_and(|(id, _, _)| id == m.id)) {
                let fit = {
                    let scale = (area.width() / w as f32).min(area.height() / h as f32);
                    vec2(w as f32 * scale, h as f32 * scale)
                };
                let pixels = vec2(w as f32, h as f32) / ui.ctx().pixels_per_point();
                let size = match self.preview_zoom { 1 => pixels, 2 => pixels * 2.0, _ => fit };
                ui.painter().with_clip_rect(area).image(texture.id(), Rect::from_center_size(area.center(), size), Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
            } else {
                let message = if m.kind == MediaKind::Video && !media::ffmpeg_available() {
                    "FFmpeg is required for video preview"
                } else if self.media.error.is_some() {
                    "Cannot decode this media. Check the file and FFmpeg installation."
                } else {
                    "Loading source preview..."
                };
                ui.painter().text(view.center(), Align2::CENTER_CENTER, message, FontId::proportional(14.0), TEXT_DIM);
            }
        } else {
            ui.painter().text(view.center(), Align2::CENTER_CENTER, "Select an item in the Project panel", FontId::proportional(14.0), TEXT_DIM);
        }
        if let Some(m) = self.sel_media.and_then(|id| self.project.media(id)) {
            ui.painter().text(
                view.left_bottom() + vec2(8.0, -8.0),
                Align2::LEFT_BOTTOM,
                format!("{}  {}x{}  {}", m.name, m.width, m.height, timecode(m.duration, self.project.fps)),
                FontId::monospace(12.0),
                Color32::from_white_alpha(200),
            );
        }
    }

    pub fn transport_bar(&mut self, ui: &mut egui::Ui) {
        let end = self.seq_end().max(1.0);
        // scrub bar
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::click_and_drag());
        let line = Rect::from_min_max(egui::pos2(r.left() + 6.0, r.center().y - 1.0), egui::pos2(r.right() - 6.0, r.center().y + 1.0));
        ui.painter().rect_filled(line, 1.0, Color32::from_rgb(70, 70, 70));
        if let (Some(a), Some(b)) = (self.project.in_pt, self.project.out_pt) {
            let x = |t: f64| line.left() + (t / end).clamp(0.0, 1.0) as f32 * line.width();
            ui.painter().rect_filled(Rect::from_x_y_ranges(x(a)..=x(b.max(a)), line.y_range()), 0.0, ACCENT.gamma_multiply(0.7));
        }
        if resp.is_pointer_button_down_on() {
            if let Some(p) = resp.interact_pointer_pos() {
                self.playing = false;
                self.seek((((p.x - line.left()) / line.width()).clamp(0.0, 1.0) as f64) * end);
            }
        }
        let hx = line.left() + (self.playhead / end).clamp(0.0, 1.0) as f32 * line.width();
        ui.painter().circle_filled(egui::pos2(hx, r.center().y), 5.0, ACCENT);

        // timecode row
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(timecode(self.playhead, self.project.fps)).color(ACCENT).monospace().size(18.0));
            egui::ComboBox::from_id_salt("preview_res")
                .selected_text(match self.preview_div {
                    1 => "Full",
                    2 => "1/2",
                    _ => "1/4",
                })
                .width(60.0)
                .show_ui(ui, |ui| {
                    for (d, l) in [(1, "Full"), (2, "1/2"), (4, "1/4")] {
                        ui.selectable_value(&mut self.preview_div, d, l);
                    }
                });
            egui::ComboBox::from_id_salt("preview_zoom")
                .selected_text(["Fit", "100%", "200%"][self.preview_zoom as usize])
                .width(55.0)
                .show_ui(ui, |ui| {
                    for (zoom, label) in [(0, "Fit"), (1, "100%"), (2, "200%")] {
                        ui.selectable_value(&mut self.preview_zoom, zoom, label);
                    }
                });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(timecode(self.seq_end(), self.project.fps)).monospace().size(18.0).color(TEXT));
            });
        });
        // buttons row
        ui.horizontal(|ui| {
            let w = 28.0 * 9.0 + 6.0 * 8.0;
            ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
            if icon_button(ui, Icon::Marker, false, 28.0, "Add marker (M)").clicked() {
                self.project.markers.push(self.playhead);
            }
            if icon_button(ui, Icon::MarkIn, self.project.in_pt.is_some(), 28.0, "Mark in (I)").clicked() {
                self.project.in_pt = Some(self.playhead);
            }
            if icon_button(ui, Icon::MarkOut, self.project.out_pt.is_some(), 28.0, "Mark out (O)").clicked() {
                self.project.out_pt = Some(self.playhead);
            }
            if icon_button(ui, Icon::ToStart, false, 28.0, "Go to start (Home)").clicked() {
                self.seek(0.0);
            }
            if icon_button(ui, Icon::StepBack, false, 28.0, "Step back (Left)").clicked() {
                self.playing = false;
                self.seek(self.playhead - self.frame_dur());
            }
            let icon = if self.playing { Icon::Pause } else { Icon::Play };
            if icon_button(ui, icon, self.playing, 28.0, "Play / Pause (Space)").clicked() {
                self.toggle_play();
            }
            if icon_button(ui, Icon::StepFwd, false, 28.0, "Step forward (Right)").clicked() {
                self.playing = false;
                self.seek(self.playhead + self.frame_dur());
            }
            if icon_button(ui, Icon::ToEnd, false, 28.0, "Go to end (End)").clicked() {
                self.seek(self.seq_end());
            }
            if icon_button(ui, Icon::Close, false, 28.0, "Clear in/out").clicked() {
                self.project.in_pt = None;
                self.project.out_pt = None;
            }
        });
    }
}

pub fn fit_rect(area: Rect) -> Rect {
    let aspect = 16.0 / 9.0;
    let (mut w, mut h) = (area.width(), area.height());
    if w / h > aspect {
        w = h * aspect;
    } else {
        h = w / aspect;
    }
    Rect::from_center_size(area.center(), vec2(w, h))
}
