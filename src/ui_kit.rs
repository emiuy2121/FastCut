use eframe::egui::{self, vec2, Color32, Pos2, Rect, Response, Sense, Stroke, Ui};

pub const BG: Color32 = Color32::from_rgb(22, 22, 22);
pub const PANEL: Color32 = Color32::from_rgb(35, 35, 35);
pub const PANEL_DARK: Color32 = Color32::from_rgb(29, 29, 29);
pub const BORDER: Color32 = Color32::from_rgb(14, 14, 14);
pub const TEXT: Color32 = Color32::from_rgb(200, 200, 200);
pub const TEXT_DIM: Color32 = Color32::from_rgb(128, 128, 128);
pub const ACCENT: Color32 = Color32::from_rgb(45, 140, 235);
pub const CLIP_VIDEO: Color32 = Color32::from_rgb(28, 64, 120);
pub const CLIP_STILL: Color32 = Color32::from_rgb(92, 52, 128);
pub const CLIP_AUDIO: Color32 = Color32::from_rgb(14, 98, 44);
pub const CLIP_GFX: Color32 = Color32::from_rgb(150, 70, 150);

pub fn apply_theme(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = PANEL;
    v.extreme_bg_color = Color32::from_rgb(18, 18, 18);
    v.faint_bg_color = Color32::from_rgb(38, 38, 38);
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = Color32::from_rgb(34, 90, 150);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = PANEL;
    w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    w.inactive.bg_fill = Color32::from_rgb(56, 56, 56);
    w.inactive.weak_bg_fill = Color32::from_rgb(50, 50, 50);
    w.hovered.bg_fill = Color32::from_rgb(72, 72, 72);
    w.hovered.weak_bg_fill = Color32::from_rgb(64, 64, 64);
    w.active.bg_fill = ACCENT;
    w.active.weak_bg_fill = ACCENT;
    let cr = egui::CornerRadius::same(2);
    w.noninteractive.corner_radius = cr;
    w.inactive.corner_radius = cr;
    w.hovered.corner_radius = cr;
    w.active.corner_radius = cr;
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(6.0, 4.0);
        s.spacing.button_padding = vec2(8.0, 3.0);
        s.spacing.slider_width = 150.0;
        s.spacing.interact_size.y = 20.0;
    });
}

pub fn panel_frame() -> egui::Frame {
    egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, BORDER)).inner_margin(egui::Margin::same(6))
}

pub fn timecode(t: f64, fps: f64) -> String {
    let t = t.max(0.0);
    let total_frames = (t * fps + 1e-6).floor() as u64;
    let f = fps.round().max(1.0) as u64;
    let frames = total_frames % f;
    let secs = total_frames / f;
    format!("{:02}:{:02}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60, frames)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Play,
    Pause,
    StepBack,
    StepFwd,
    ToStart,
    ToEnd,
    Razor,
    Select,
    Marker,
    MarkIn,
    MarkOut,
    Eye,
    Lock,
    Plus,
    Stopwatch,
    Diamond,
    Magnet,
}

pub fn icon_button(ui: &mut Ui, icon: Icon, active: bool, size: f32, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let resp = resp.on_hover_text(tip);
    let p = ui.painter();
    if active {
        p.rect_filled(rect, 3.0, Color32::from_rgb(50, 50, 50));
    } else if resp.hovered() {
        p.rect_filled(rect, 3.0, Color32::from_rgb(44, 44, 44));
    }
    let col = if active { ACCENT } else if resp.hovered() { Color32::WHITE } else { TEXT };
    draw_icon(p, icon, rect.shrink(size * 0.24), col);
    resp
}

pub fn draw_icon(p: &egui::Painter, icon: Icon, r: Rect, col: Color32) {
    let c = r.center();
    let (w, h) = (r.width(), r.height());
    let s = Stroke::new(1.6, col);
    let tri = |pts: [Pos2; 3]| {
        p.add(egui::Shape::convex_polygon(pts.to_vec(), col, Stroke::NONE));
    };
    match icon {
        Icon::Play => tri([Pos2::new(r.left() + w * 0.1, r.top()), Pos2::new(r.left() + w * 0.1, r.bottom()), Pos2::new(r.right(), c.y)]),
        Icon::Pause => {
            p.rect_filled(Rect::from_min_size(r.min, vec2(w * 0.32, h)), 0.0, col);
            p.rect_filled(Rect::from_min_size(Pos2::new(r.right() - w * 0.32, r.top()), vec2(w * 0.32, h)), 0.0, col);
        }
        Icon::StepBack => {
            p.line_segment([Pos2::new(r.left(), r.top()), Pos2::new(r.left(), r.bottom())], s);
            tri([Pos2::new(r.right(), r.top()), Pos2::new(r.right(), r.bottom()), Pos2::new(r.left() + 2.0, c.y)]);
        }
        Icon::StepFwd => {
            p.line_segment([Pos2::new(r.right(), r.top()), Pos2::new(r.right(), r.bottom())], s);
            tri([Pos2::new(r.left(), r.top()), Pos2::new(r.left(), r.bottom()), Pos2::new(r.right() - 2.0, c.y)]);
        }
        Icon::ToStart => {
            p.line_segment([Pos2::new(r.left(), r.top()), Pos2::new(r.left(), r.bottom())], s);
            tri([Pos2::new(c.x + w * 0.3, r.top()), Pos2::new(c.x + w * 0.3, r.bottom()), Pos2::new(r.left() + 2.0, c.y)]);
        }
        Icon::ToEnd => {
            p.line_segment([Pos2::new(r.right(), r.top()), Pos2::new(r.right(), r.bottom())], s);
            tri([Pos2::new(c.x - w * 0.3, r.top()), Pos2::new(c.x - w * 0.3, r.bottom()), Pos2::new(r.right() - 2.0, c.y)]);
        }
        Icon::Razor => {
            p.line_segment([Pos2::new(r.left(), r.bottom()), Pos2::new(r.right(), r.top())], Stroke::new(2.4, col));
            p.line_segment([Pos2::new(r.left(), r.top() + 1.0), Pos2::new(c.x, c.y)], s);
        }
        Icon::Select => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(r.left() + 1.0, r.top()),
                    Pos2::new(r.left() + 1.0, r.bottom()),
                    Pos2::new(c.x - 1.0, c.y + h * 0.2),
                    Pos2::new(r.right(), c.y + h * 0.2),
                ],
                col,
                Stroke::NONE,
            ));
        }
        Icon::Marker => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(r.left() + 1.0, r.top()),
                    Pos2::new(r.right() - 1.0, r.top()),
                    Pos2::new(r.right() - 1.0, c.y + 1.0),
                    Pos2::new(c.x, r.bottom()),
                    Pos2::new(r.left() + 1.0, c.y + 1.0),
                ],
                col,
                Stroke::NONE,
            ));
        }
        Icon::MarkIn => {
            p.line_segment([Pos2::new(r.right(), r.top()), Pos2::new(c.x, r.top())], s);
            p.line_segment([Pos2::new(c.x, r.top()), Pos2::new(c.x, r.bottom())], s);
            p.line_segment([Pos2::new(c.x, r.bottom()), Pos2::new(r.right(), r.bottom())], s);
        }
        Icon::MarkOut => {
            p.line_segment([Pos2::new(r.left(), r.top()), Pos2::new(c.x, r.top())], s);
            p.line_segment([Pos2::new(c.x, r.top()), Pos2::new(c.x, r.bottom())], s);
            p.line_segment([Pos2::new(c.x, r.bottom()), Pos2::new(r.left(), r.bottom())], s);
        }
        Icon::Eye => {
            p.add(egui::Shape::ellipse_stroke(c, vec2(w * 0.5, h * 0.3), s));
            p.circle_filled(c, h * 0.16, col);
        }
        Icon::Lock => {
            p.rect_filled(Rect::from_min_max(Pos2::new(r.left(), c.y), r.max), 1.0, col);
            p.circle_stroke(Pos2::new(c.x, c.y - h * 0.05), w * 0.25, s);
        }
        Icon::Plus => {
            p.line_segment([Pos2::new(r.left(), c.y), Pos2::new(r.right(), c.y)], s);
            p.line_segment([Pos2::new(c.x, r.top()), Pos2::new(c.x, r.bottom())], s);
        }
        Icon::Stopwatch => {
            p.circle_stroke(Pos2::new(c.x, c.y + h * 0.08), w * 0.42, s);
            p.line_segment([Pos2::new(c.x, c.y + h * 0.08), Pos2::new(c.x, c.y - h * 0.2)], s);
            p.line_segment([Pos2::new(c.x - 2.0, r.top()), Pos2::new(c.x + 2.0, r.top())], s);
        }
        Icon::Diamond => {
            p.add(egui::Shape::convex_polygon(
                vec![Pos2::new(c.x, r.top()), Pos2::new(r.right(), c.y), Pos2::new(c.x, r.bottom()), Pos2::new(r.left(), c.y)],
                col,
                Stroke::NONE,
            ));
        }
        Icon::Magnet => {
            p.circle_stroke(Pos2::new(c.x, c.y + h * 0.1), w * 0.38, Stroke::new(2.4, col));
            p.rect_filled(Rect::from_min_size(Pos2::new(r.left(), c.y + h * 0.15), vec2(w * 0.2, h * 0.35)), 0.0, col);
            p.rect_filled(Rect::from_min_size(Pos2::new(r.right() - w * 0.2, c.y + h * 0.15), vec2(w * 0.2, h * 0.35)), 0.0, col);
        }
    }
}

/// A Lumetri-style labelled slider row. Double-click resets to `default`. Returns true on change.
pub fn slider_row(ui: &mut Ui, label: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, default: f32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized([86.0, 18.0], egui::Label::new(egui::RichText::new(label).color(TEXT_DIM)));
        let r = ui.add(egui::Slider::new(v, range).fixed_decimals(2).trailing_fill(true));
        if r.changed() {
            changed = true;
        }
        if r.double_clicked() || r.secondary_clicked() {
            *v = default;
            changed = true;
        }
    });
    changed
}

pub fn section_header(ui: &mut Ui, title: &str) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, PANEL_DARK);
    ui.painter().text(
        rect.left_center() + vec2(8.0, 0.0),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(13.0),
        Color32::WHITE,
    );
}
