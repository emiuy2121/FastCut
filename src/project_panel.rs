use crate::app::App;
use crate::model::*;
use crate::ui_kit::*;
use eframe::egui::{self, vec2, Align2, Color32, FontId, Sense};

impl App {
    pub fn project_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(format!("Project: {}", self.project.name)).color(egui::Color32::WHITE));
        });
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search").desired_width(ui.available_width() - 80.0));
            let n = self.project.media.len();
            ui.label(egui::RichText::new(format!("{n} items")).color(TEXT_DIM));
        });
        ui.horizontal(|ui| {
            if ui.button("Import…").on_hover_text("Import media (Ctrl+I) – or drop files here").clicked() {
                self.import_dialog();
            }
            if ui.button("+ Bars").on_hover_text("New color bars").clicked() {
                self.project.add_generated("Color Bars", MediaKind::Bars, 5.0);
            }
            if ui.button("+ Matte").on_hover_text("New color matte").clicked() {
                let n = self.project.media.len() as u8;
                let c = [(40 + n * 37) % 200, (90 + n * 53) % 200, (140 + n * 29) % 220];
                self.project.add_generated("Color Matte", MediaKind::Matte(c), 5.0);
            }
            if ui.add_enabled(self.sel_media.is_some(), egui::Button::new("Delete")).clicked() {
                if let Some(id) = self.sel_media.take() {
                    self.project.media.retain(|m| m.id != id);
                    for t in &mut self.project.tracks {
                        t.clips.retain(|c| c.kind != ClipKind::Media(id));
                    }
                }
            }
        });
        ui.add_space(2.0);

        let mut bins: Vec<String> = Vec::new();
        for m in &self.project.media {
            if !bins.contains(&m.bin) {
                bins.push(m.bin.clone());
            }
        }
        let q = self.search.to_lowercase();
        let mut add: Option<Id> = None;
        let mut select: Option<Id> = None;
        let mut toggle: Option<String> = None;
        egui::Frame::new().fill(Color32::from_rgb(26, 26, 26)).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if self.project.media.is_empty() {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| {
                        ui.label(egui::RichText::new("Drop media here or click Import…").color(TEXT_DIM));
                    });
                }
                for bin in &bins {
                    let open = !self.closed_bins.contains(bin);
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                    let tri = if open { "v" } else { ">" };
                    ui.painter().text(r.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, tri, FontId::monospace(12.0), TEXT_DIM);
                    ui.painter().rect_filled(egui::Rect::from_min_size(r.left_center() + vec2(20.0, -5.0), vec2(14.0, 10.0)), 2.0, Color32::from_rgb(160, 160, 160));
                    ui.painter().text(r.left_center() + vec2(42.0, 0.0), Align2::LEFT_CENTER, bin, FontId::proportional(13.0), TEXT);
                    if resp.clicked() {
                        toggle = Some(bin.clone());
                    }
                    if !open {
                        continue;
                    }
                    for m in self.project.media.iter().filter(|m| &m.bin == bin && (q.is_empty() || m.name.to_lowercase().contains(&q))) {
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click_and_drag());
                        let sel = self.sel_media == Some(m.id);
                        if sel {
                            ui.painter().rect_filled(r, 0.0, Color32::from_rgb(40, 75, 120));
                        } else if resp.hovered() {
                            ui.painter().rect_filled(r, 0.0, Color32::from_rgb(40, 40, 40));
                        }
                        let tr = egui::Rect::from_min_size(r.left_top() + vec2(28.0, 2.0), vec2(48.0, 26.0));
                        ui.painter().rect_filled(tr, 2.0, Color32::from_rgb(60, 40, 10));
                        if let Some(t) = self.thumbs.get(&m.id) {
                            ui.painter().image(t.id(), tr, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                        } else if m.kind == MediaKind::Audio {
                            ui.painter().rect_filled(tr, 2.0, CLIP_AUDIO);
                        }
                        ui.painter().text(r.left_center() + vec2(86.0, 0.0), Align2::LEFT_CENTER, &m.name, FontId::proportional(13.0), TEXT);
                        let dur = if m.kind.is_still() && m.kind != MediaKind::Bars { String::new() } else { timecode(m.duration, self.project.fps) };
                        ui.painter().text(r.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, dur, FontId::monospace(11.0), TEXT_DIM);
                        if resp.clicked() {
                            select = Some(m.id);
                        }
                        if resp.double_clicked() {
                            add = Some(m.id);
                        }
                        if resp.drag_started() {
                            resp.dnd_set_drag_payload(m.id);
                            select = Some(m.id);
                        }
                        resp.on_hover_text("Double-click to add at playhead, or drag onto the timeline");
                    }
                }
            });
        });
        if let Some(b) = toggle {
            if !self.closed_bins.remove(&b) {
                self.closed_bins.insert(b);
            }
        }
        if let Some(id) = select {
            self.sel_media = Some(id);
        }
        if let Some(id) = add {
            self.add_media_at_playhead(id);
        }
    }
}
