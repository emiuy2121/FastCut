use crate::anim::Ease;
use crate::app::App;
use crate::model::*;
use crate::monitor::fit_rect;
use crate::ui_kit::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind};

pub fn new_layer_kinds() -> Vec<(&'static str, LayerKind)> {
    vec![
        ("Text", LayerKind::Text { text: "Your Title".into(), size: 120.0, color: [255, 255, 255], bold: true }),
        ("Rectangle", LayerKind::Rect { w: 500.0, h: 260.0, radius: 24.0, color: [45, 140, 235] }),
        ("Ellipse", LayerKind::Ellipse { w: 320.0, h: 320.0, color: [235, 90, 70] }),
    ]
}

const PRESETS: [&str; 7] = ["Fade In", "Fade Out", "Slide In (Left)", "Pop In", "Spin", "Drift Up", "Clear Animation"];

impl App {
    pub fn gfx_clip_id(&self) -> Option<Id> {
        let is_g = |c: &Clip| matches!(c.kind, ClipKind::Graphics(_));
        if let Some(c) = self.sel_clip.and_then(|i| self.project.clip(i)).filter(|c| is_g(c)) {
            return Some(c.id);
        }
        self.project
            .tracks
            .iter()
            .rev()
            .find_map(|t| t.clips.iter().find(|c| is_g(c) && self.playhead >= c.start && self.playhead < c.end()))
            .map(|c| c.id)
    }

    fn gfx_comp(&self, cid: Id) -> Option<&Comp> {
        match &self.project.clip(cid)?.kind {
            ClipKind::Graphics(c) => Some(c),
            _ => None,
        }
    }

    pub fn layer_mut(&mut self, cid: Id, lid: Id) -> Option<&mut Layer> {
        match &mut self.project.clip_mut(cid)?.kind {
            ClipKind::Graphics(c) => c.layers.iter_mut().find(|l| l.id == lid),
            _ => None,
        }
    }

    pub fn sel_layer_ids(&self) -> Option<(Id, Id)> {
        let cid = self.gfx_clip_id()?;
        let lid = self.sel_layer?;
        self.gfx_comp(cid)?.layers.iter().any(|l| l.id == lid).then_some((cid, lid))
    }

    fn comp_time(&self, cid: Id) -> f32 {
        self.project.clip(cid).map(|c| (self.playhead - c.start).max(0.0) as f32).unwrap_or(0.0)
    }

    pub fn add_layer(&mut self, kind: LayerKind, label: &str) {
        let cid = match self.gfx_clip_id() {
            Some(c) => c,
            None => match self.project.add_graphics_clip(Comp::default(), "Graphics", self.playhead, 5.0) {
                Some(c) => c,
                None => {
                    self.status = "No free video track space at the playhead".into();
                    return;
                }
            },
        };
        self.sel_clip = Some(cid);
        let dur = self.project.clip(cid).map(|c| c.duration as f32).unwrap_or(5.0);
        let lid = self.project.new_id();
        let n = self.gfx_comp(cid).map(|c| c.layers.len()).unwrap_or(0);
        let layer = Layer::new(lid, &format!("{label} {}", n + 1), kind, dur);
        if let ClipKind::Graphics(c) = &mut self.project.clip_mut(cid).unwrap().kind {
            c.layers.push(layer);
        }
        self.sel_layer = Some(lid);
    }

    pub fn layer_basic_props(&mut self, ui: &mut egui::Ui) {
        let Some((cid, lid)) = self.sel_layer_ids() else {
            ui.label(egui::RichText::new("No layer selected.").color(TEXT_DIM));
            return;
        };
        let Some(l) = self.layer_mut(cid, lid) else { return };
        ui.text_edit_singleline(&mut l.name);
        match &mut l.kind {
            LayerKind::Text { color, .. } => {
                ui.horizontal(|ui| {
                    ui.label("Fill");
                    ui.color_edit_button_srgb(color);
                    ui.label(egui::RichText::new("Edit the text in the Text tab").color(TEXT_DIM));
                });
            }
            LayerKind::Rect { w, h, radius, color } => {
                slider_row(ui, "Width", w, 10.0..=1920.0, 500.0);
                slider_row(ui, "Height", h, 10.0..=1080.0, 260.0);
                slider_row(ui, "Roundness", radius, 0.0..=300.0, 24.0);
                ui.horizontal(|ui| {
                    ui.label("Fill");
                    ui.color_edit_button_srgb(color);
                });
            }
            LayerKind::Ellipse { w, h, color } => {
                slider_row(ui, "Width", w, 10.0..=1920.0, 320.0);
                slider_row(ui, "Height", h, 10.0..=1080.0, 320.0);
                ui.horizontal(|ui| {
                    ui.label("Fill");
                    ui.color_edit_button_srgb(color);
                });
            }
        }
    }

    pub fn effect_controls_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Effect Controls").strong());
        ui.separator();
        let Some(cid) = self.gfx_clip_id() else {
            ui.label(egui::RichText::new("Add a Text / Shape layer from the Graphics menu to begin.").color(TEXT_DIM));
            if ui.button("+ Add Text Layer").clicked() {
                let (l, k) = new_layer_kinds().remove(0);
                self.add_layer(k, l);
            }
            return;
        };
        let Some((cid, lid)) = self.sel_layer_ids().map(|x| (x.0, x.1)).or_else(|| {
            let l = self.gfx_comp(cid)?.layers.last()?.id;
            Some((cid, l))
        }) else {
            ui.label(egui::RichText::new("This composition has no layers.").color(TEXT_DIM));
            return;
        };
        self.sel_layer = Some(lid);
        let tc = self.comp_time(cid);
        let cstart = self.project.clip(cid).map(|c| c.start).unwrap_or(0.0);
        let mut goto: Option<f32> = None;
        let mut sel_key = self.sel_key;
        egui::ScrollArea::vertical().show(ui, |ui| {
            let Some(l) = self.layer_mut(cid, lid) else { return };
            section_header(ui, "Layer");
            ui.text_edit_singleline(&mut l.name);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Blend").color(TEXT_DIM));
                egui::ComboBox::from_id_salt("blend").selected_text(l.blend.label()).show_ui(ui, |ui| {
                    for b in Blend::ALL {
                        ui.selectable_value(&mut l.blend, b, b.label());
                    }
                });
            });
            section_header(ui, "Transform");
            let ranges: [(f32, f32, f64); 5] = [(-4000.0, 6000.0, 1.0), (-4000.0, 5000.0, 1.0), (0.0, 1000.0, 0.5), (-3600.0, 3600.0, 0.5), (0.0, 100.0, 0.5)];
            for i in 0..5 {
                let p = l.prop_mut(i);
                ui.horizontal(|ui| {
                    if icon_button(ui, Icon::Stopwatch, p.animated(), 20.0, "Toggle animation (stopwatch)").clicked() {
                        p.toggle_animation(tc);
                    }
                    ui.add_sized([78.0, 18.0], egui::Label::new(egui::RichText::new(PROP_NAMES[i]).color(TEXT_DIM)));
                    let mut v = p.eval(tc);
                    let (lo, hi, sp) = ranges[i];
                    if ui.add(egui::DragValue::new(&mut v).speed(sp).range(lo..=hi).fixed_decimals(1)).changed() {
                        p.edit(tc, v);
                    }
                    if p.animated() {
                        if icon_button(ui, Icon::StepBack, false, 20.0, "Previous keyframe").clicked() {
                            goto = p.keys.iter().rev().find(|k| k.t < tc - 1e-3).map(|k| k.t);
                        }
                        let on = p.key_index_at(tc, 0.02);
                        if icon_button(ui, Icon::Diamond, on.is_some(), 20.0, "Add / remove keyframe").clicked() {
                            match on {
                                Some(k) => {
                                    p.keys.remove(k);
                                    if p.keys.is_empty() {
                                        p.value = v;
                                    }
                                }
                                None => p.set_key(tc, v, Ease::EaseInOut),
                            }
                        }
                        if icon_button(ui, Icon::StepFwd, false, 20.0, "Next keyframe").clicked() {
                            goto = p.keys.iter().find(|k| k.t > tc + 1e-3).map(|k| k.t);
                        }
                    }
                });
                if let Some(ki) = p.key_index_at(tc, 0.02) {
                    ui.horizontal(|ui| {
                        ui.add_space(26.0);
                        ui.label(egui::RichText::new("Easing").color(TEXT_DIM).size(11.0));
                        let cur = p.keys[ki].ease;
                        egui::ComboBox::from_id_salt(("ease", i)).selected_text(cur.label()).width(100.0).show_ui(ui, |ui| {
                            for e in Ease::ALL {
                                if ui.selectable_label(cur == e, e.label()).clicked() {
                                    p.keys[ki].ease = e;
                                }
                            }
                        });
                    });
                }
            }
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Duration").color(TEXT_DIM));
                ui.add(egui::DragValue::new(&mut l.in_t).speed(0.05).range(0.0..=3600.0).prefix("in ").suffix("s"));
                ui.add(egui::DragValue::new(&mut l.out_t).speed(0.05).range(0.0..=3600.0).prefix("out ").suffix("s"));
            });
            section_header(ui, "Content");
            let _ = &mut sel_key;
            self.layer_basic_props(ui);
            section_header(ui, "Layer Order");
            ui.horizontal(|ui| {
                if icon_button(ui, Icon::Up, false, 24.0, "Move layer up").clicked() {
                    self.move_layer(cid, lid, 1);
                }
                if icon_button(ui, Icon::Down, false, 24.0, "Move layer down").clicked() {
                    self.move_layer(cid, lid, -1);
                }
                if icon_button(ui, Icon::Duplicate, false, 24.0, "Duplicate layer").clicked() {
                    self.duplicate_layer(cid, lid);
                }
                if icon_button(ui, Icon::Trash, false, 24.0, "Delete layer").clicked() {
                    self.delete_layer(cid, lid);
                }
            });
        });
        if let Some(t) = goto {
            self.seek(cstart + t as f64);
        }
    }

    fn move_layer(&mut self, cid: Id, lid: Id, d: i32) {
        if let Some(ClipKind::Graphics(c)) = self.project.clip_mut(cid).map(|c| &mut c.kind) {
            if let Some(i) = c.layers.iter().position(|l| l.id == lid) {
                let j = (i as i32 + d).clamp(0, c.layers.len() as i32 - 1) as usize;
                c.layers.swap(i, j);
            }
        }
    }

    fn duplicate_layer(&mut self, cid: Id, lid: Id) {
        let nid = self.project.new_id();
        if let Some(ClipKind::Graphics(c)) = self.project.clip_mut(cid).map(|c| &mut c.kind) {
            if let Some(i) = c.layers.iter().position(|l| l.id == lid) {
                let mut l = c.layers[i].clone();
                l.id = nid;
                l.name = format!("{} copy", l.name);
                l.pos_x.value += 40.0;
                l.pos_y.value += 40.0;
                c.layers.insert(i + 1, l);
                self.sel_layer = Some(nid);
            }
        }
    }

    fn delete_layer(&mut self, cid: Id, lid: Id) {
        if let Some(ClipKind::Graphics(c)) = self.project.clip_mut(cid).map(|c| &mut c.kind) {
            c.layers.retain(|l| l.id != lid);
        }
        self.sel_layer = None;
    }

    pub fn info_effects_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Info").strong());
        ui.separator();
        let tc = self.gfx_clip_id().map(|c| self.comp_time(c)).unwrap_or(0.0);
        ui.label(egui::RichText::new(format!("Comp time  {:.2}s   {}", tc, timecode(self.playhead, self.project.fps))).monospace().color(TEXT_DIM));
        if let Some((cid, lid)) = self.sel_layer_ids() {
            if let Some(l) = self.gfx_comp(cid).and_then(|c| c.layers.iter().find(|l| l.id == lid)) {
                ui.label(egui::RichText::new(format!(
                    "{}\nPos {:.0}, {:.0}   Scale {:.0}%\nRot {:.1}   Opacity {:.0}%",
                    l.name,
                    l.pos_x.eval(tc),
                    l.pos_y.eval(tc),
                    l.scale.eval(tc),
                    l.rotation.eval(tc),
                    l.opacity.eval(tc)
                )).monospace().size(11.0).color(TEXT_DIM));
            }
        }
        ui.add_space(8.0);
        section_header(ui, "Animation Presets");
        ui.label(egui::RichText::new("Applies to the selected layer, starting at its in-point.").color(TEXT_DIM).size(11.0));
        for name in PRESETS {
            if ui.add_sized([ui.available_width(), 24.0], egui::Button::new(name)).clicked() {
                self.apply_preset(name);
            }
        }
        ui.add_space(8.0);
        section_header(ui, "Add Layer");
        for (label, kind) in new_layer_kinds() {
            if ui.add_sized([ui.available_width(), 24.0], egui::Button::new(label)).clicked() {
                self.add_layer(kind, label);
            }
        }
    }

    fn apply_preset(&mut self, name: &str) {
        let Some((cid, lid)) = self.sel_layer_ids() else {
            self.status = "Select a layer first".into();
            return;
        };
        let Some(l) = self.layer_mut(cid, lid) else { return };
        let (a, b) = (l.in_t, l.out_t);
        let d = (b - a).max(0.2);
        let q = 0.6f32.min(d / 2.0);
        match name {
            "Fade In" => {
                l.opacity.keys.clear();
                l.opacity.set_key(a, 0.0, Ease::EaseOut);
                l.opacity.set_key(a + q, 100.0, Ease::Linear);
            }
            "Fade Out" => {
                l.opacity.keys.clear();
                l.opacity.set_key(b - q, 100.0, Ease::EaseIn);
                l.opacity.set_key(b, 0.0, Ease::Linear);
            }
            "Slide In (Left)" => {
                let x = l.pos_x.eval(a);
                l.pos_x.keys.clear();
                l.pos_x.set_key(a, x - 700.0, Ease::EaseOut);
                l.pos_x.set_key(a + q, x, Ease::Linear);
            }
            "Pop In" => {
                l.scale.keys.clear();
                l.scale.set_key(a, 0.0, Ease::Overshoot);
                l.scale.set_key(a + q, 100.0, Ease::Linear);
            }
            "Spin" => {
                l.rotation.keys.clear();
                l.rotation.set_key(a, 0.0, Ease::EaseInOut);
                l.rotation.set_key(b, 360.0, Ease::Linear);
            }
            "Drift Up" => {
                let y = l.pos_y.eval(a);
                l.pos_y.keys.clear();
                l.pos_y.set_key(a, y + 60.0, Ease::EaseOut);
                l.pos_y.set_key(b, y - 60.0, Ease::Linear);
            }
            _ => {
                for i in 0..5 {
                    let p = l.prop_mut(i);
                    p.value = p.eval(a);
                    p.keys.clear();
                }
            }
        }
    }

    fn layer_box(&self, l: &Layer, tc: f32) -> (egui::Pos2, egui::Vec2) {
        let s = l.scale.eval(tc) / 100.0;
        let (w, h) = match &l.kind {
            LayerKind::Text { text, size, .. } => (size * 0.55 * text.chars().count().max(1) as f32, size * 1.2),
            LayerKind::Rect { w, h, .. } | LayerKind::Ellipse { w, h, .. } => (*w, *h),
        };
        (pos2(l.pos_x.eval(tc), l.pos_y.eval(tc)), vec2(w * s, h * s))
    }

    pub fn comp_viewer(&mut self, ui: &mut egui::Ui) {
        let ctrl_h = 78.0;
        let avail = ui.available_size();
        let (area, resp) = ui.allocate_exact_size(vec2(avail.x, (avail.y - ctrl_h).max(60.0)), Sense::click_and_drag());
        ui.painter().rect_filled(area, 0.0, Color32::from_rgb(18, 18, 18));
        let view = fit_rect(area.shrink(8.0));
        if let Some(t) = &self.tex {
            ui.painter().image(t.id(), view, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        ui.painter().rect_stroke(view, 0.0, Stroke::new(1.0, Color32::from_gray(70)), StrokeKind::Outside);
        if let Some(cid) = self.gfx_clip_id() {
            let tc = self.comp_time(cid);
            let s = view.width() / PROJ_W;
            let boxes: Vec<(Id, egui::Pos2, egui::Vec2)> = self
                .gfx_comp(cid)
                .map(|c| c.layers.iter().filter(|l| l.active(tc)).map(|l| {
                    let (p, sz) = self.layer_box(l, tc);
                    (l.id, p, sz)
                }).collect())
                .unwrap_or_default();
            let to_screen = |p: egui::Pos2| pos2(view.left() + p.x * s, view.top() + p.y * s);
            if resp.drag_started() || resp.clicked() {
                if let Some(m) = resp.interact_pointer_pos() {
                    if let Some(b) = boxes.iter().rev().find(|(_, p, sz)| Rect::from_center_size(to_screen(*p), *sz * s).contains(m)) {
                        self.sel_layer = Some(b.0);
                    }
                }
            }
            if resp.dragged() {
                if let (Some(lid), d) = (self.sel_layer, resp.drag_delta()) {
                    if let Some(l) = self.layer_mut(cid, lid) {
                        let (x, y) = (l.pos_x.eval(tc) + d.x / s, l.pos_y.eval(tc) + d.y / s);
                        l.pos_x.edit(tc, x);
                        l.pos_y.edit(tc, y);
                    }
                }
            }
            if let Some(b) = boxes.iter().find(|b| Some(b.0) == self.sel_layer) {
                let r = Rect::from_center_size(to_screen(b.1), b.2 * s);
                let p = ui.painter().with_clip_rect(area);
                p.rect_stroke(r, 0.0, Stroke::new(1.5, ACCENT), StrokeKind::Outside);
                for c in [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()] {
                    p.rect_filled(Rect::from_center_size(c, vec2(6.0, 6.0)), 0.0, Color32::WHITE);
                }
            }
        } else {
            ui.painter().text(view.center(), Align2::CENTER_CENTER, "No graphics clip at playhead", FontId::proportional(14.0), TEXT_DIM);
        }
        self.transport_bar(ui);
    }

    pub fn layer_timeline(&mut self, ui: &mut egui::Ui) {
        let Some(cid) = self.gfx_clip_id() else {
            ui.label(egui::RichText::new("No graphics clip at playhead. Add a layer from the Graphics menu.").color(TEXT_DIM));
            return;
        };
        let (cstart, cdur) = self.project.clip(cid).map(|c| (c.start, c.duration)).unwrap_or((0.0, 5.0));
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(timecode(self.playhead, self.project.fps)).color(ACCENT).monospace().size(18.0));
            for (l, k) in new_layer_kinds() {
                let icon = match &k {
                    LayerKind::Text { .. } => Icon::Type,
                    LayerKind::Rect { .. } => Icon::Rectangle,
                    LayerKind::Ellipse { .. } => Icon::Ellipse,
                };
                if icon_button(ui, icon, false, 24.0, &format!("Add {l} layer")).clicked() {
                    self.add_layer(k, l);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(egui::Slider::new(&mut self.gfx_pps, 20.0..=500.0).logarithmic(true).show_value(false));
            });
        });
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        if rect.width() < 300.0 {
            return;
        }
        let name_w = 230.0;
        let ruler_h = 20.0;
        let area = Rect::from_min_max(pos2(rect.left() + name_w, rect.top() + ruler_h), rect.right_bottom());
        let ruler = Rect::from_min_max(pos2(area.left(), rect.top()), pos2(rect.right(), rect.top() + ruler_h));
        let pps = self.gfx_pps as f32;
        let x_of = |t: f32, sc: f32| area.left() + (t - sc) * pps;
        if ui.rect_contains_pointer(rect) {
            let d = ui.input(|i| i.smooth_scroll_delta);
            self.gfx_scroll = (self.gfx_scroll - (d.x + d.y) as f64 / self.gfx_pps).max(0.0);
        }
        let sc = self.gfx_scroll as f32;
        let tc = self.comp_time(cid);
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, Color32::from_rgb(24, 24, 24));
        p.rect_filled(ruler, 0.0, Color32::from_rgb(30, 30, 30));

        let bg = ui.interact(Rect::from_min_max(pos2(area.left(), rect.top()), rect.right_bottom()), ui.id().with("gl_bg"), Sense::click_and_drag());
        if bg.is_pointer_button_down_on() {
            if let Some(m) = bg.interact_pointer_pos() {
                self.playing = false;
                let t = ((m.x - area.left()) / pps + sc).clamp(0.0, cdur as f32);
                self.seek(cstart + t as f64);
            }
        }
        // ruler ticks
        let step = [0.1f32, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0].into_iter().find(|s| s * pps >= 70.0).unwrap_or(10.0);
        let mut t = (sc / step).floor() * step;
        while x_of(t, sc) < rect.right() {
            let x = x_of(t, sc);
            if x >= area.left() {
                p.line_segment([pos2(x, ruler.bottom() - 7.0), pos2(x, ruler.bottom())], Stroke::new(1.0, TEXT_DIM));
                p.text(pos2(x + 3.0, ruler.top() + 2.0), Align2::LEFT_TOP, format!("{t:.1}s"), FontId::monospace(10.0), TEXT_DIM);
            }
            t += step;
        }
        let end_x = x_of(cdur as f32, sc);
        let body = p.with_clip_rect(area);
        body.rect_filled(Rect::from_min_max(pos2(end_x.max(area.left()), area.top()), area.right_bottom()), 0.0, Color32::from_black_alpha(60));

        let layers: Vec<(Id, String, bool, bool, f32, f32, [u8; 3], Blend)> = self
            .gfx_comp(cid)
            .map(|c| c.layers.iter().rev().map(|l| (l.id, l.name.clone(), l.visible, l.expanded, l.in_t, l.out_t, l.color(), l.blend)).collect())
            .unwrap_or_default();
        let (row_h, prop_h) = (24.0, 20.0);
        let mut y = area.top() + 2.0;
        let head = p.with_clip_rect(Rect::from_min_max(pos2(rect.left(), area.top()), pos2(area.left(), rect.bottom())));
        let mut del_key: Option<(Id, usize, usize)> = None;
        for (lid, name, vis, expanded, tin, tout, col, blend) in layers {
            if y > rect.bottom() {
                break;
            }
            let sel = self.sel_layer == Some(lid);
            let row = Rect::from_min_size(pos2(rect.left(), y), vec2(rect.width(), row_h));
            if sel {
                p.rect_filled(row, 0.0, Color32::from_rgb(44, 54, 70));
            }
            // header widgets
            let eye = Rect::from_min_size(pos2(rect.left() + 4.0, y + 4.0), vec2(16.0, 16.0));
            let arrow = Rect::from_min_size(pos2(rect.left() + 22.0, y + 2.0), vec2(18.0, 20.0));
            let namer = Rect::from_min_max(pos2(rect.left() + 58.0, y), pos2(rect.left() + name_w - 62.0, y + row_h));
            let blendr = Rect::from_min_max(pos2(rect.left() + name_w - 60.0, y), pos2(rect.left() + name_w - 2.0, y + row_h));
            draw_icon(&head, Icon::Eye, eye, if vis { Color32::WHITE } else { Color32::from_gray(80) });
            draw_icon(&head, if expanded { Icon::ChevronDown } else { Icon::ChevronRight }, arrow.shrink(5.0), TEXT_DIM);
            head.rect_filled(Rect::from_min_size(pos2(rect.left() + 42.0, y + 6.0), vec2(12.0, 12.0)), 2.0, Color32::from_rgb(col[0], col[1], col[2]));
            head.with_clip_rect(namer).text(namer.left_center(), Align2::LEFT_CENTER, &name, FontId::proportional(12.5), Color32::WHITE);
            head.text(blendr.left_center(), Align2::LEFT_CENTER, blend.label(), FontId::proportional(11.0), ACCENT);
            let id = ui.id().with(("gl", lid));
            if ui.interact(eye, id.with("eye"), Sense::click()).clicked() {
                if let Some(l) = self.layer_mut(cid, lid) {
                    l.visible = !l.visible;
                }
            }
            if ui.interact(arrow, id.with("arr"), Sense::click()).clicked() {
                if let Some(l) = self.layer_mut(cid, lid) {
                    l.expanded = !l.expanded;
                }
            }
            if ui.interact(namer, id.with("name"), Sense::click()).clicked() {
                self.sel_layer = Some(lid);
            }
            if ui.interact(blendr, id.with("blend"), Sense::click()).clicked() {
                if let Some(l) = self.layer_mut(cid, lid) {
                    let i = Blend::ALL.iter().position(|b| *b == l.blend).unwrap_or(0);
                    l.blend = Blend::ALL[(i + 1) % Blend::ALL.len()];
                }
            }
            // bar
            let bar = Rect::from_min_max(pos2(x_of(tin, sc), y + 4.0), pos2(x_of(tout, sc), y + row_h - 4.0));
            body.rect_filled(bar, 3.0, Color32::from_rgba_unmultiplied(col[0], col[1], col[2], 150));
            body.rect_stroke(bar, 3.0, Stroke::new(if sel { 1.5 } else { 0.0 }, Color32::WHITE), StrokeKind::Inside);
            let clip_ok = |r: Rect| r.intersect(area);
            let lh = clip_ok(Rect::from_min_size(bar.left_top(), vec2(6.0, bar.height())));
            let rh = clip_ok(Rect::from_min_size(pos2(bar.right() - 6.0, bar.top()), vec2(6.0, bar.height())));
            let mid = clip_ok(Rect::from_min_max(pos2(bar.left() + 6.0, bar.top()), pos2(bar.right() - 6.0, bar.bottom())));
            for (r, mode) in [(lh, 0), (rh, 1), (mid, 2)] {
                if r.width() < 1.0 {
                    continue;
                }
                let resp = ui.interact(r, id.with(("bar", mode)), Sense::click_and_drag());
                if mode != 2 {
                    resp.clone().on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                }
                if resp.clicked() || resp.drag_started() {
                    self.sel_layer = Some(lid);
                }
                if resp.dragged() {
                    let d = resp.drag_delta().x / pps;
                    if let Some(l) = self.layer_mut(cid, lid) {
                        match mode {
                            0 => l.in_t = (l.in_t + d).clamp(0.0, l.out_t - 0.1),
                            1 => l.out_t = (l.out_t + d).max(l.in_t + 0.1),
                            _ => {
                                let d = d.max(-l.in_t);
                                l.in_t += d;
                                l.out_t += d;
                            }
                        }
                    }
                }
            }
            y += row_h;
            if expanded {
                for pi in 0..5 {
                    let prow = Rect::from_min_size(pos2(rect.left(), y), vec2(rect.width(), prop_h));
                    if prow.top() > rect.bottom() {
                        break;
                    }
                    p.rect_filled(prow, 0.0, Color32::from_rgb(28, 28, 30));
                    let sw = Rect::from_min_size(pos2(rect.left() + 38.0, y + 2.0), vec2(16.0, 16.0));
                    let Some(l) = self.layer_mut(cid, lid) else { continue };
                    let prop = l.prop(pi).clone();
                    draw_icon(&head, Icon::Stopwatch, sw, if prop.animated() { ACCENT } else { Color32::from_gray(110) });
                    head.text(pos2(rect.left() + 60.0, y + prop_h / 2.0), Align2::LEFT_CENTER, format!("{}  {:.1}", PROP_NAMES[pi], prop.eval(tc)), FontId::proportional(11.5), TEXT_DIM);
                    if ui.interact(sw, id.with(("sw", pi)), Sense::click()).clicked() {
                        if let Some(l) = self.layer_mut(cid, lid) {
                            l.prop_mut(pi).toggle_animation(tc);
                        }
                    }
                    for (ki, k) in prop.keys.iter().enumerate() {
                        let c = pos2(x_of(k.t, sc), y + prop_h / 2.0);
                        if c.x < area.left() - 8.0 || c.x > rect.right() + 8.0 {
                            continue;
                        }
                        let kr = Rect::from_center_size(c, vec2(12.0, 14.0)).intersect(area);
                        if kr.width() < 1.0 {
                            continue;
                        }
                        let selk = self.sel_key == Some((lid, pi, ki));
                        draw_icon(&body, Icon::Diamond, Rect::from_center_size(c, vec2(11.0, 11.0)), if selk { Color32::WHITE } else { Color32::from_rgb(235, 190, 60) });
                        let kresp = ui.interact(kr, id.with(("key", pi, ki)), Sense::click_and_drag());
                        if kresp.clicked() || kresp.drag_started() {
                            self.sel_key = Some((lid, pi, ki));
                            self.sel_layer = Some(lid);
                        }
                        if kresp.secondary_clicked() {
                            del_key = Some((lid, pi, ki));
                        }
                        if kresp.dragged() {
                            if let Some(m) = kresp.interact_pointer_pos() {
                                let nt = (m.x - area.left()) / pps + sc;
                                if let Some(l) = self.layer_mut(cid, lid) {
                                    let ks = &l.prop(pi).keys;
                                    let lo = if ki > 0 { ks[ki - 1].t + 0.02 } else { 0.0 };
                                    let hi = if ki + 1 < ks.len() { ks[ki + 1].t - 0.02 } else { f32::MAX };
                                    l.prop_mut(pi).move_key(ki, nt.clamp(lo, hi.max(lo)));
                                }
                            }
                        }
                    }
                    y += prop_h;
                }
            }
        }
        if let Some((lid, pi, ki)) = del_key {
            if let Some(l) = self.layer_mut(cid, lid) {
                let pr = l.prop_mut(pi);
                if ki < pr.keys.len() {
                    pr.keys.remove(ki);
                }
            }
            self.sel_key = None;
        }
        // playhead
        let hx = x_of(tc, sc);
        if hx >= area.left() && hx <= rect.right() {
            p.line_segment([pos2(hx, rect.top()), pos2(hx, rect.bottom())], Stroke::new(1.5, ACCENT));
            p.rect_filled(Rect::from_center_size(pos2(hx, rect.top() + 8.0), vec2(12.0, 14.0)), 2.0, ACCENT);
        }
    }
}
