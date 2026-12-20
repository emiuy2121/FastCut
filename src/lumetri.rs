use crate::app::{App, RightTab};
use crate::grading::*;
use crate::model::*;
use crate::ui_kit::*;
use eframe::egui::{self, pos2, vec2, Color32, Mesh, Rect, Sense, Shape, Stroke};

const LABEL_COLORS: [Color32; 6] = [
    Color32::from_rgb(90, 90, 90),
    Color32::from_rgb(200, 70, 70),
    Color32::from_rgb(220, 150, 50),
    Color32::from_rgb(90, 180, 90),
    Color32::from_rgb(70, 140, 220),
    Color32::from_rgb(170, 90, 200),
];

impl App {
    pub fn right_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (t, l) in [
                (RightTab::Controls, "Controls"),
                (RightTab::Lumetri, "Lumetri Color"),
                (RightTab::Essential, "Essential Graphics"),
                (RightTab::Text, "Text"),
            ] {
                let sel = self.right_tab == t;
                let r = ui.add(egui::Button::new(egui::RichText::new(l).color(if sel { Color32::WHITE } else { TEXT_DIM })).frame(false));
                if sel {
                    ui.painter().line_segment([r.rect.left_bottom(), r.rect.right_bottom()], Stroke::new(2.0, ACCENT));
                }
                if r.clicked() {
                    self.right_tab = t;
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.right_tab {
            RightTab::Controls => self.controls_tab(ui),
            RightTab::Lumetri => self.lumetri_tab(ui),
            RightTab::Essential => self.essential_tab(ui),
            RightTab::Text => self.text_tab(ui),
        });
    }

    fn controls_tab(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.sel_clip else {
            ui.label(egui::RichText::new("Select a clip in the timeline.").color(TEXT_DIM));
            return;
        };
        let fps = self.project.fps;
        let Some(c) = self.project.clip_mut(id) else { return };
        section_header(ui, "Clip");
        ui.text_edit_singleline(&mut c.name);
        ui.label(egui::RichText::new(format!("Start {}   Duration {}", timecode(c.start, fps), timecode(c.duration, fps))).monospace().color(TEXT_DIM));
        section_header(ui, "Opacity");
        let mut o = c.opacity * 100.0;
        if slider_row(ui, "Opacity %", &mut o, 0.0..=100.0, 100.0) {
            c.opacity = o / 100.0;
        }
        section_header(ui, "Speed / Time Remapping");
        let mut sp = (c.x.speed * 100.0) as f32;
        if slider_row(ui, "Speed %", &mut sp, 5.0..=1000.0, 100.0) {
            let span = c.duration * c.x.speed;
            c.x.speed = (sp / 100.0) as f64;
            c.duration = (span / c.x.speed).max(MIN_CLIP);
        }
        ui.checkbox(&mut c.x.reverse, "Reverse");
        ui.horizontal(|ui| {
            ui.label("Blend");
            egui::ComboBox::from_id_salt("clipblend").selected_text(c.x.blend.label()).show_ui(ui, |ui| {
                for b in Blend::ALL {
                    ui.selectable_value(&mut c.x.blend, b, b.label());
                }
            });
            ui.label("Label");
            for (i, col) in LABEL_COLORS.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::click());
                ui.painter().rect_filled(r, 2.0, *col);
                if c.x.label as usize == i {
                    ui.painter().rect_stroke(r, 2.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Outside);
                }
                if resp.clicked() {
                    c.x.label = i as u8;
                }
            }
        });
        section_header(ui, "Transitions");
        for (label, slot) in [("In", 0), ("Out", 1)] {
            let cur = if slot == 0 { &mut c.x.trans_in } else { &mut c.x.trans_out };
            ui.horizontal(|ui| {
                ui.label(label);
                let name = cur.map(|t| t.0.label()).unwrap_or("None");
                egui::ComboBox::from_id_salt(("trans", slot)).selected_text(name).show_ui(ui, |ui| {
                    if ui.selectable_label(cur.is_none(), "None").clicked() {
                        *cur = None;
                    }
                    for t in Trans::ALL {
                        if ui.selectable_label(false, t.label()).clicked() {
                            *cur = Some((t, cur.map(|c| c.1).unwrap_or(0.5)));
                        }
                    }
                });
                if let Some((_, d)) = cur {
                    ui.add(egui::DragValue::new(d).speed(0.05).range(0.1..=5.0).suffix(" s"));
                }
            });
        }
        section_header(ui, "Video Effects");
        let mut remove = None;
        for (i, e) in c.x.fx.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(e.label()).color(TEXT));
                match e {
                    Fx::Blur(v) | Fx::Sharpen(v) | Fx::Vignette(v) | Fx::Sepia(v) | Fx::Pixelate(v) | Fx::Posterize(v) | Fx::Noise(v) | Fx::Glow(v) | Fx::Crop(v) | Fx::Wave(v) | Fx::RgbSplit(v) | Fx::LumaKey { thresh: v } => {
                        ui.add(egui::DragValue::new(v).speed(0.05));
                    }
                    Fx::ChromaKey { color, tol } => {
                        ui.color_edit_button_srgb(color);
                        ui.add(egui::DragValue::new(tol).speed(0.01).range(0.0..=1.0));
                    }
                    _ => {}
                }
                if icon_button(ui, Icon::Trash, false, 20.0, "Remove effect").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            c.x.fx.remove(i);
        }
        egui::ComboBox::from_id_salt("addfx").selected_text("+ Add effect").show_ui(ui, |ui| {
            for f in Fx::library() {
                if ui.selectable_label(false, f.label()).clicked() {
                    c.x.fx.push(f);
                }
            }
        });
        section_header(ui, "Audio (Essential Sound)");
        slider_row(ui, "Volume", &mut c.volume, 0.0..=2.0, 1.0);
        let a = &mut c.x.audio;
        slider_row(ui, "Pan", &mut a.pan, -1.0..=1.0, 0.0);
        slider_row(ui, "Fade in (s)", &mut a.fade_in, 0.0..=5.0, 0.0);
        slider_row(ui, "Fade out (s)", &mut a.fade_out, 0.0..=5.0, 0.0);
        slider_row(ui, "Rumble cut (Hz)", &mut a.highpass, 0.0..=400.0, 0.0);
        slider_row(ui, "Hiss cut (Hz)", &mut a.lowpass, 0.0..=20000.0, 0.0);
        slider_row(ui, "Bass dB", &mut a.bass, -12.0..=12.0, 0.0);
        slider_row(ui, "Treble dB", &mut a.treble, -12.0..=12.0, 0.0);
        slider_row(ui, "Reverb", &mut a.reverb, 0.0..=1.0, 0.0);
        slider_row(ui, "Echo", &mut a.echo, 0.0..=1.0, 0.0);
        slider_row(ui, "Pitch (semitones)", &mut a.pitch, -12.0..=12.0, 0.0);
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut a.denoise, "Reduce noise");
            ui.checkbox(&mut a.compress, "Compressor");
            ui.checkbox(&mut a.limiter, "Limiter");
            ui.checkbox(&mut a.loudnorm, "Loudness match (-16 LUFS)");
            ui.checkbox(&mut a.duck, "Duck under dialogue");
        });
    }

    fn lumetri_tab(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.target_media_clip() else {
            ui.label(egui::RichText::new("Park the playhead over a video/image clip or select one to grade it.").color(TEXT_DIM));
            return;
        };
        let name = self.project.clip(id).map(|c| c.name.clone()).unwrap_or_default();
        ui.label(egui::RichText::new(format!("Grading: {name}")).color(TEXT));
        let mut chan = self.curve_channel;
        let Some(g) = self.project.clip_mut(id).map(|c| &mut c.grade) else { return };
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("presets").selected_text("Presets").show_ui(ui, |ui| {
                for p in PRESETS {
                    if ui.selectable_label(false, p.name).clicked() {
                        *g = (p.build)();
                    }
                }
            });
            if ui.button("Reset").clicked() {
                *g = Grade::default();
            }
        });
        section_header(ui, "Basic Correction");
        slider_row(ui, "Temperature", &mut g.temperature, -1.0..=1.0, 0.0);
        slider_row(ui, "Tint", &mut g.tint, -1.0..=1.0, 0.0);
        slider_row(ui, "Exposure", &mut g.exposure, -4.0..=4.0, 0.0);
        slider_row(ui, "Contrast", &mut g.contrast, -1.0..=1.0, 0.0);
        slider_row(ui, "Highlights", &mut g.highlights, -1.0..=1.0, 0.0);
        slider_row(ui, "Shadows", &mut g.shadows, -1.0..=1.0, 0.0);
        slider_row(ui, "Whites", &mut g.whites, -1.0..=1.0, 0.0);
        slider_row(ui, "Blacks", &mut g.blacks, -1.0..=1.0, 0.0);
        slider_row(ui, "Saturation", &mut g.saturation, -1.0..=1.0, 0.0);
        section_header(ui, "Creative");
        slider_row(ui, "Vibrance", &mut g.vibrance, -1.0..=1.0, 0.0);
        slider_row(ui, "Faded Film", &mut g.fade, 0.0..=1.0, 0.0);
        section_header(ui, "Curves");
        ui.horizontal(|ui| {
            for (i, l) in ["RGB", "R", "G", "B"].iter().enumerate() {
                ui.selectable_value(&mut chan, i, *l);
            }
            if ui.small_button("Reset curve").clicked() {
                g.curves[chan] = CURVE_IDENTITY;
            }
        });
        curve_widget(ui, &mut g.curves[chan], chan);
        section_header(ui, "Color Wheels");
        ui.horizontal(|ui| {
            let w = ((ui.available_width() - 16.0) / 3.0).clamp(70.0, 130.0);
            for (i, l) in ["Shadows", "Midtones", "Highlights"].iter().enumerate() {
                ui.vertical(|ui| {
                    ui.set_width(w);
                    wheel_widget(ui, &mut g.wheels[i], w - 8.0);
                    ui.label(egui::RichText::new(*l).color(TEXT_DIM).size(11.0));
                    ui.add(egui::Slider::new(&mut g.wheels[i].lum, -0.5..=0.5).show_value(false));
                });
            }
        });
        self.curve_channel = chan;
    }

    fn essential_tab(&mut self, ui: &mut egui::Ui) {
        section_header(ui, "Add");
        ui.horizontal_wrapped(|ui| {
            for (label, kind) in crate::graphics::new_layer_kinds() {
                if ui.button(label).clicked() {
                    self.add_layer(kind, label);
                }
            }
        });
        section_header(ui, "Layer");
        self.layer_basic_props(ui);
    }

    fn text_tab(&mut self, ui: &mut egui::Ui) {
        section_header(ui, "Text");
        let Some((cid, lid)) = self.sel_layer_ids() else {
            ui.label(egui::RichText::new("Select a text layer in the Graphics workspace.").color(TEXT_DIM));
            return;
        };
        if let Some(l) = self.layer_mut(cid, lid) {
            match &mut l.kind {
                LayerKind::Text { text, size, color, bold } => {
                    ui.add(egui::TextEdit::multiline(text).desired_rows(3).desired_width(f32::INFINITY));
                    slider_row(ui, "Size", size, 10.0..=400.0, 100.0);
                    ui.checkbox(bold, "Bold");
                    ui.color_edit_button_srgb(color);
                }
                _ => {
                    ui.label(egui::RichText::new("Selected layer is not a text layer.").color(TEXT_DIM));
                }
            }
        }
    }
}

fn curve_widget(ui: &mut egui::Ui, pts: &mut [f32; CURVE_POINTS], chan: usize) {
    let side = ui.available_width().min(240.0);
    let (r, resp) = ui.allocate_exact_size(vec2(side, side), Sense::click_and_drag());
    let p = ui.painter_at(r);
    p.rect_filled(r, 2.0, Color32::from_rgb(18, 18, 18));
    for i in 1..4 {
        let f = i as f32 / 4.0;
        let c = Color32::from_rgb(45, 45, 45);
        p.line_segment([pos2(r.left() + f * side, r.top()), pos2(r.left() + f * side, r.bottom())], Stroke::new(1.0, c));
        p.line_segment([pos2(r.left(), r.top() + f * side), pos2(r.right(), r.top() + f * side)], Stroke::new(1.0, c));
    }
    let col = [Color32::WHITE, Color32::from_rgb(240, 80, 80), Color32::from_rgb(80, 220, 100), Color32::from_rgb(90, 140, 255)][chan];
    let to = |x: f32, y: f32| pos2(r.left() + x * side, r.bottom() - y * side);
    let line: Vec<_> = (0..=48).map(|i| {
        let x = i as f32 / 48.0;
        to(x, curve_eval(pts, x))
    }).collect();
    p.add(Shape::line(line, Stroke::new(1.5, col)));
    let id = ui.id().with(("curve", chan));
    let mut active: Option<usize> = ui.data(|d| d.get_temp(id));
    if resp.drag_started() {
        if let Some(m) = resp.interact_pointer_pos() {
            active = (0..CURVE_POINTS).min_by(|&a, &b| {
                let da = to(a as f32 / 4.0, pts[a]).distance(m);
                let db = to(b as f32 / 4.0, pts[b]).distance(m);
                da.total_cmp(&db)
            });
        }
    }
    if resp.dragged() {
        if let (Some(i), Some(m)) = (active, resp.interact_pointer_pos()) {
            pts[i] = ((r.bottom() - m.y) / side).clamp(0.0, 1.0);
        }
    }
    ui.data_mut(|d| d.insert_temp(id, active));
    if resp.double_clicked() {
        *pts = CURVE_IDENTITY;
    }
    for (i, y) in pts.iter().enumerate() {
        p.circle_filled(to(i as f32 / 4.0, *y), 4.0, col);
    }
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Color32 {
    let k = |n: f32| {
        let kk = (n + h * 6.0) % 6.0;
        v - v * s * kk.min(4.0 - kk).clamp(0.0, 1.0)
    };
    Color32::from_rgb((k(5.0) * 255.0) as u8, (k(3.0) * 255.0) as u8, (k(1.0) * 255.0) as u8)
}

fn wheel_widget(ui: &mut egui::Ui, w: &mut Wheel, size: f32) {
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
    let c = r.center();
    let rad = size / 2.0 - 2.0;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(c, Color32::from_gray(90));
    let n = 48;
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        // hue positions match Wheel::rgb (red at angle 0)
        mesh.colored_vertex(pos2(c.x + rad * a.cos(), c.y - rad * a.sin()), hsv_to_rgb(a / std::f32::consts::TAU, 0.75, 0.7));
    }
    for i in 0..n {
        mesh.add_triangle(0, i + 1, i + 2);
    }
    ui.painter().add(Shape::mesh(mesh));
    ui.painter().circle_stroke(c, rad, Stroke::new(1.0, Color32::from_gray(20)));
    if resp.dragged() || resp.clicked() {
        if let Some(m) = resp.interact_pointer_pos() {
            let (mut x, mut y) = ((m.x - c.x) / rad, -(m.y - c.y) / rad);
            let l = (x * x + y * y).sqrt();
            if l > 1.0 {
                x /= l;
                y /= l;
            }
            w.x = x;
            w.y = y;
        }
    }
    if resp.double_clicked() {
        w.x = 0.0;
        w.y = 0.0;
        w.lum = 0.0;
    }
    ui.painter().circle(pos2(c.x + w.x * rad, c.y - w.y * rad), 5.0, Color32::WHITE, Stroke::new(1.5, Color32::BLACK));
    let _ = Rect::NOTHING;
}
