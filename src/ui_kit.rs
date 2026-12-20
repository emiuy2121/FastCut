use eframe::egui::{self, vec2, Color32, Pos2, Rect, Response, Sense, Stroke, Ui};
use std::sync::Arc;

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

/// Reuse upload buffers once egui has consumed their previous texture update.
pub fn upload_frame(
    ctx: &egui::Context,
    name: &str,
    texture: &mut Option<egui::TextureHandle>,
    pool: &mut Vec<Arc<egui::ColorImage>>,
    size: [usize; 2],
    rgba: &[u8],
    premultiplied: bool,
) {
    pool.retain(|image| image.resolution() == size);
    let index = match pool.iter().position(|image| Arc::strong_count(image) == 1 && Arc::weak_count(image) == 0) {
        Some(index) => index,
        None => {
            pool.push(Arc::new(egui::ColorImage::new(size, vec![Color32::TRANSPARENT; size[0] * size[1]])));
            pool.len() - 1
        }
    };
    let image = Arc::get_mut(&mut pool[index]).expect("selected frame buffer must be unique");
    for (out, pixel) in image.pixels_mut().iter_mut().zip(rgba.chunks_exact(4)) {
        *out = if premultiplied {
            Color32::from_rgba_premultiplied(pixel[0], pixel[1], pixel[2], pixel[3])
        } else {
            Color32::from_rgba_unmultiplied(pixel[0], pixel[1], pixel[2], pixel[3])
        };
    }
    let image = egui::ImageData::Color(pool[index].clone());
    match texture {
        Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
        None => *texture = Some(ctx.load_texture(name, image, egui::TextureOptions::LINEAR)),
    }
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
    TrackForward,
    TrackBackward,
    Ripple,
    Rolling,
    Rate,
    Slip,
    Slide,
    Pen,
    Rectangle,
    Ellipse,
    Hand,
    Zoom,
    Type,
    Trash,
    RippleDelete,
    Fit,
    Speaker,
    Solo,
    Close,
    Up,
    Down,
    Duplicate,
    Import,
    Bars,
    Matte,
    ChevronDown,
    ChevronRight,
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
        Icon::TrackForward | Icon::TrackBackward | Icon::Ripple | Icon::Rolling | Icon::Rate | Icon::Slip | Icon::Slide => {
            let line = |a: Pos2, b: Pos2| { p.line_segment([a, b], s); };
            let arrow = |x: f32, y: f32, dir: f32| {
                line(Pos2::new(x - dir * w * 0.18, y - h * 0.2), Pos2::new(x, y));
                line(Pos2::new(x, y), Pos2::new(x - dir * w * 0.18, y + h * 0.2));
            };
            if matches!(icon, Icon::TrackForward | Icon::TrackBackward) {
                let dir = if icon == Icon::TrackForward { 1.0 } else { -1.0 };
                for y in [r.top() + h * 0.3, r.bottom() - h * 0.3] {
                    line(Pos2::new(r.left(), y), Pos2::new(r.right(), y));
                    arrow(if dir > 0.0 { r.right() } else { r.left() }, y, dir);
                }
            } else {
                line(Pos2::new(c.x, r.top()), Pos2::new(c.x, r.bottom()));
                if matches!(icon, Icon::Rolling | Icon::Slip | Icon::Slide) {
                    line(Pos2::new(r.left(), c.y), Pos2::new(r.right(), c.y));
                    arrow(r.left(), c.y, -1.0);
                    arrow(r.right(), c.y, 1.0);
                } else {
                    line(Pos2::new(c.x, c.y), Pos2::new(r.right(), c.y));
                    arrow(r.right(), c.y, 1.0);
                }
                if icon == Icon::Rate {
                    p.circle_stroke(Pos2::new(r.left() + w * 0.25, c.y), w * 0.22, s);
                }
                if matches!(icon, Icon::Slip | Icon::Slide) {
                    let y = if icon == Icon::Slip { r.top() } else { r.bottom() };
                    line(Pos2::new(r.left(), y), Pos2::new(r.right(), y));
                }
            }
        }
        Icon::Pen => {
            p.line_segment([r.left_bottom(), r.right_top()], Stroke::new(2.4, col));
            p.line_segment([r.left_bottom(), Pos2::new(r.left() + w * 0.15, r.bottom() - h * 0.35)], s);
        }
        Icon::Rectangle => { p.rect_stroke(r, 1.0, s, egui::StrokeKind::Inside); }
        Icon::Ellipse => { p.add(egui::Shape::ellipse_stroke(c, vec2(w * 0.5, h * 0.5), s)); }
        Icon::Hand => {
            p.line_segment([Pos2::new(c.x, r.top()), Pos2::new(c.x, c.y)], s);
            p.line_segment([Pos2::new(c.x - w * 0.2, r.top() + h * 0.1), Pos2::new(c.x - w * 0.2, c.y)], s);
            p.line_segment([Pos2::new(c.x + w * 0.2, r.top() + h * 0.15), Pos2::new(c.x + w * 0.2, c.y)], s);
            p.line_segment([Pos2::new(r.left(), c.y), Pos2::new(c.x - w * 0.2, r.bottom())], s);
            p.line_segment([Pos2::new(c.x - w * 0.2, r.bottom()), Pos2::new(r.right(), c.y)], s);
        }
        Icon::Zoom => {
            p.circle_stroke(Pos2::new(c.x - w * 0.13, c.y - h * 0.13), w * 0.32, s);
            p.line_segment([Pos2::new(c.x + w * 0.1, c.y + h * 0.1), r.right_bottom()], s);
        }
        Icon::Type => {
            p.line_segment([r.left_top(), r.right_top()], s);
            p.line_segment([Pos2::new(c.x, r.top()), Pos2::new(c.x, r.bottom())], s);
            p.line_segment([Pos2::new(c.x - w * 0.25, r.bottom()), Pos2::new(c.x + w * 0.25, r.bottom())], s);
        }
        Icon::Trash | Icon::RippleDelete => {
            p.line_segment([Pos2::new(r.left(), r.top() + h * 0.2), Pos2::new(r.right(), r.top() + h * 0.2)], s);
            p.rect_stroke(Rect::from_min_max(Pos2::new(r.left() + w * 0.2, r.top() + h * 0.3), Pos2::new(r.right() - w * 0.2, r.bottom())), 1.0, s, egui::StrokeKind::Inside);
            if icon == Icon::RippleDelete {
                p.line_segment([Pos2::new(r.left(), c.y), Pos2::new(c.x, c.y)], Stroke::new(2.4, ACCENT));
            }
        }
        Icon::Fit => {
            p.rect_stroke(r, 0.0, s, egui::StrokeKind::Inside);
            p.line_segment([r.left_top(), r.right_bottom()], s);
        }
        Icon::Speaker => {
            p.add(egui::Shape::convex_polygon(vec![
                Pos2::new(r.left(), c.y - h * 0.2), Pos2::new(c.x - w * 0.15, c.y - h * 0.2),
                Pos2::new(c.x + w * 0.15, r.top()), Pos2::new(c.x + w * 0.15, r.bottom()),
                Pos2::new(c.x - w * 0.15, c.y + h * 0.2), Pos2::new(r.left(), c.y + h * 0.2),
            ], col, Stroke::NONE));
            p.line_segment([Pos2::new(c.x + w * 0.28, c.y - h * 0.23), Pos2::new(r.right(), c.y)], s);
            p.line_segment([Pos2::new(r.right(), c.y), Pos2::new(c.x + w * 0.28, c.y + h * 0.23)], s);
        }
        Icon::Solo => {
            p.circle_stroke(c, w * 0.42, s);
            p.circle_filled(c, w * 0.16, col);
        }
        Icon::Close => {
            p.line_segment([r.left_top(), r.right_bottom()], s);
            p.line_segment([r.right_top(), r.left_bottom()], s);
        }
        Icon::Up | Icon::Down => {
            let (top, bottom) = if icon == Icon::Up { (r.top(), r.bottom()) } else { (r.bottom(), r.top()) };
            p.line_segment([Pos2::new(c.x, top), Pos2::new(c.x, bottom)], s);
            p.line_segment([Pos2::new(c.x, top), Pos2::new(r.left(), c.y)], s);
            p.line_segment([Pos2::new(c.x, top), Pos2::new(r.right(), c.y)], s);
        }
        Icon::Duplicate => {
            p.rect_stroke(Rect::from_min_max(r.min, Pos2::new(r.right() - w * 0.25, r.bottom() - h * 0.25)), 1.0, s, egui::StrokeKind::Inside);
            p.rect_stroke(Rect::from_min_max(Pos2::new(r.left() + w * 0.25, r.top() + h * 0.25), r.max), 1.0, s, egui::StrokeKind::Inside);
        }
        Icon::Import => {
            p.line_segment([Pos2::new(r.left(), c.y), r.left_bottom()], s);
            p.line_segment([r.left_bottom(), r.right_bottom()], s);
            p.line_segment([r.right_bottom(), Pos2::new(r.right(), c.y)], s);
            p.line_segment([Pos2::new(c.x, r.top()), Pos2::new(c.x, c.y + h * 0.2)], s);
            p.line_segment([Pos2::new(c.x - w * 0.2, c.y), Pos2::new(c.x, c.y + h * 0.2)], s);
            p.line_segment([Pos2::new(c.x, c.y + h * 0.2), Pos2::new(c.x + w * 0.2, c.y)], s);
        }
        Icon::Bars => {
            for i in 0..4 {
                let x = r.left() + i as f32 * w * 0.25;
                p.rect_filled(Rect::from_min_size(Pos2::new(x, r.top()), vec2(w * 0.2, h)), 0.0, col.gamma_multiply(0.35 + i as f32 * 0.2));
            }
        }
        Icon::Matte => {
            p.rect_filled(r, 1.0, col);
        }
        Icon::ChevronDown => {
            p.line_segment([Pos2::new(r.left(), r.top() + h * 0.3), Pos2::new(c.x, r.bottom() - h * 0.2)], s);
            p.line_segment([Pos2::new(c.x, r.bottom() - h * 0.2), Pos2::new(r.right(), r.top() + h * 0.3)], s);
        }
        Icon::ChevronRight => {
            p.line_segment([Pos2::new(r.left() + w * 0.3, r.top()), Pos2::new(r.right() - w * 0.2, c.y)], s);
            p.line_segment([Pos2::new(r.right() - w * 0.2, c.y), Pos2::new(r.left() + w * 0.3, r.bottom())], s);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_upload_reuses_released_buffer() {
        let ctx = egui::Context::default();
        let mut texture = None;
        let mut pool = Vec::new();
        let rgba = [255, 0, 0, 255, 0, 255, 0, 255];
        for _ in 0..3 {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                upload_frame(ui.ctx(), "test", &mut texture, &mut pool, [2, 1], &rgba, false);
            });
            output.textures_delta.clear();
            drop(output);
        }
        assert_eq!(pool.len(), 1);
        assert_eq!(pool[0].pixels(), [Color32::RED, Color32::GREEN]);
    }

    #[test]
    fn preview_upload_does_not_change_pending_frame() {
        let ctx = egui::Context::default();
        let mut texture = None;
        let mut pool = Vec::new();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            upload_frame(ui.ctx(), "test-pending", &mut texture, &mut pool, [1, 1], &[255, 0, 0, 255], false);
            upload_frame(ui.ctx(), "test-pending", &mut texture, &mut pool, [1, 1], &[0, 255, 0, 255], false);
        });
        assert_eq!(pool.len(), 2);
        assert_eq!(pool[0].pixels(), [Color32::RED]);
        assert_eq!(pool[1].pixels(), [Color32::GREEN]);
        output.textures_delta.clear();
    }
}
