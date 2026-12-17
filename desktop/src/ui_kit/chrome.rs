// SPDX-License-Identifier: BSD-3-Clause

use super::*;

pub fn window_controls(ui: &mut Ui, maximized: bool, can_close: bool, labels: [&str; 3]) {
    use egui::ViewportCommand;

    let size = vec2(28., 26.);
    let buttons = [
        (0u8, true, ViewportCommand::Minimized(true)),
        (1u8, true, ViewportCommand::Maximized(!maximized)),
        (2u8, can_close, ViewportCommand::Close),
    ];
    for ((kind, enabled, command), label) in buttons.into_iter().zip(labels).rev() {
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(size, sense);
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
        if ui.is_rect_visible(rect) {
            let hovered = enabled && response.hovered();
            let pressed = enabled && response.is_pointer_button_down_on();
            let painter = ui.painter();
            let (bg, fg) = if kind == 2 && (hovered || pressed) {
                (
                    if pressed {
                        Color32::from_rgb(176, 46, 40)
                    } else {
                        Color32::from_rgb(208, 56, 48)
                    },
                    Color32::WHITE,
                )
            } else if pressed {
                (
                    ui.visuals().widgets.active.weak_bg_fill,
                    ui.visuals().strong_text_color(),
                )
            } else if hovered {
                (
                    ui.visuals().widgets.hovered.weak_bg_fill,
                    ui.visuals().strong_text_color(),
                )
            } else {
                (
                    Color32::TRANSPARENT,
                    if enabled {
                        ui.visuals().weak_text_color()
                    } else {
                        ui.visuals().weak_text_color().linear_multiply(0.45)
                    },
                )
            };
            if bg != Color32::TRANSPARENT {
                painter.rect_filled(rect, CornerRadius::same(RADIUS_SM), bg);
            }
            let c = rect.center();
            let stroke = Stroke::new(1.3_f32, fg);
            match kind {
                0 => {
                    painter.line_segment([c + vec2(-4.5, 2.5), c + vec2(4.5, 2.5)], stroke);
                }
                1 if maximized => {
                    let front = Rect::from_center_size(c + vec2(-1.2, 1.2), vec2(7., 7.));
                    painter.rect_stroke(front, 1., stroke, StrokeKind::Middle);
                    let back = Rect::from_center_size(c + vec2(1.4, -1.4), vec2(7., 7.));
                    painter.line_segment(
                        [Pos2::new(back.left(), back.top()), back.right_top()],
                        stroke,
                    );
                    painter.line_segment([back.right_top(), back.right_bottom()], stroke);
                }
                1 => {
                    let box_rect = Rect::from_center_size(c, vec2(8.5, 8.5));
                    painter.rect_stroke(box_rect, 1., stroke, StrokeKind::Middle);
                }
                _ => {
                    painter.line_segment([c + vec2(-4., -4.), c + vec2(4., 4.)], stroke);
                    painter.line_segment([c + vec2(-4., 4.), c + vec2(4., -4.)], stroke);
                }
            }
        }
        if response.on_hover_text(label).clicked() && enabled {
            ui.ctx().send_viewport_cmd(command);
        }
    }
}

pub fn handle_window_drag(ui: &Ui, response: &egui::Response, maximized: bool) {
    use egui::ViewportCommand;
    if response.double_clicked() {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    } else if response.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}
