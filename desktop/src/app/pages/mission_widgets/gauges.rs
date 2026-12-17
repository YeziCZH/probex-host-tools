// SPDX-License-Identifier: BSD-3-Clause

use super::*;

pub(super) fn number_widget(
    ui: &mut egui::Ui,
    widget: &ViewWidget,
    signals: &[ViewSignal],
    samples: &[&ViewSample],
    language: Language,
) {
    let Some((index, signal)) = widget
        .signals
        .first()
        .and_then(|id| signal_index(signals, id))
        .map(|index| (index, &signals[index]))
    else {
        ui.label(language.t("No signal selected.", "未选择信号。"));
        return;
    };
    let value = latest(samples, index);
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new(value.map_or_else(|| "—".into(), format_number))
                .size(29.)
                .strong(),
        );
        ui.label(
            egui::RichText::new(if signal.unit.is_empty() {
                signal.label.clone()
            } else {
                format!("{} · {}", signal.label, signal.unit)
            })
            .small()
            .color(ui.visuals().weak_text_color()),
        );
        if let Some([min, max]) = signal.range {
            ui.label(
                egui::RichText::new(format!("{} … {}", format_number(min), format_number(max)))
                    .small()
                    .color(ui.visuals().weak_text_color()),
            );
        }
    });
}

pub(super) fn gauge_widget(
    ui: &mut egui::Ui,
    widget: &ViewWidget,
    signals: &[ViewSignal],
    samples: &[&ViewSample],
) {
    let Some((index, signal)) = widget
        .signals
        .first()
        .and_then(|id| signal_index(signals, id))
        .map(|index| (index, &signals[index]))
    else {
        ui.label("No signal selected.");
        return;
    };
    let value = latest(samples, index);
    let bounds = metric_bounds(signal, samples, index);
    let (response, painter) = ui.allocate_painter(
        egui::vec2(ui.available_width().max(180.), 150.),
        egui::Sense::hover(),
    );
    let rect = response.rect;
    let center = egui::pos2(rect.center().x, rect.bottom() - 15.);
    let radius = (rect.width().min(rect.height() * 1.65) * 0.4).max(40.);
    let weak = ui.visuals().widgets.noninteractive.bg_stroke.color;
    let color = Color32::from_rgb(signal.color[0], signal.color[1], signal.color[2]);
    painter.add(egui::Shape::line(
        arc_points(
            center,
            radius,
            std::f32::consts::PI,
            std::f32::consts::TAU,
            48,
        ),
        egui::Stroke::new(8_f32, weak.linear_multiply(0.7)),
    ));
    if let Some(value) = value {
        let end = std::f32::consts::PI + fraction(value, bounds) * std::f32::consts::PI;
        painter.add(egui::Shape::line(
            arc_points(center, radius, std::f32::consts::PI, end, 32),
            egui::Stroke::new(8_f32, color),
        ));
        painter.text(
            egui::pos2(center.x, center.y - 22.),
            egui::Align2::CENTER_CENTER,
            format_number(value),
            egui::FontId::proportional(25.),
            ui.visuals().strong_text_color(),
        );
    }
    painter.text(
        egui::pos2(center.x, center.y),
        egui::Align2::CENTER_CENTER,
        signal.unit.clone(),
        egui::FontId::proportional(11.),
        ui.visuals().weak_text_color(),
    );
    painter.text(
        egui::pos2(rect.left() + 8., rect.bottom() - 4.),
        egui::Align2::LEFT_BOTTOM,
        format_number(bounds[0]),
        egui::FontId::monospace(10.),
        ui.visuals().weak_text_color(),
    );
    painter.text(
        egui::pos2(rect.right() - 8., rect.bottom() - 4.),
        egui::Align2::RIGHT_BOTTOM,
        format_number(bounds[1]),
        egui::FontId::monospace(10.),
        ui.visuals().weak_text_color(),
    );
}

pub(super) fn progress_widget(
    ui: &mut egui::Ui,
    widget: &ViewWidget,
    signals: &[ViewSignal],
    samples: &[&ViewSample],
) {
    let Some((index, signal)) = widget
        .signals
        .first()
        .and_then(|id| signal_index(signals, id))
        .map(|index| (index, &signals[index]))
    else {
        ui.label("No signal selected.");
        return;
    };
    let value = latest(samples, index);
    let bounds = metric_bounds(signal, samples, index);
    let (response, painter) = ui.allocate_painter(
        egui::vec2(ui.available_width().max(180.), 72.),
        egui::Sense::hover(),
    );
    let rect = response.rect.shrink2(egui::vec2(8., 16.));
    let track = egui::Rect::from_min_max(
        egui::pos2(rect.left(), rect.center().y - 8.),
        egui::pos2(rect.right(), rect.center().y + 8.),
    );
    painter.rect_filled(track, 4., ui.visuals().extreme_bg_color);
    if let Some(value) = value {
        let mut fill = track;
        fill.set_right(track.left() + track.width() * fraction(value, bounds));
        painter.rect_filled(
            fill,
            4.,
            Color32::from_rgb(signal.color[0], signal.color[1], signal.color[2]),
        );
    }
    painter.text(
        egui::pos2(rect.center().x, rect.top()),
        egui::Align2::CENTER_TOP,
        value.map_or_else(
            || "—".into(),
            |value| format!("{} {}", format_number(value), signal.unit),
        ),
        egui::FontId::proportional(13.),
        ui.visuals().text_color(),
    );
}

pub(super) fn status_widget(
    ui: &mut egui::Ui,
    widget: &ViewWidget,
    signals: &[ViewSignal],
    samples: &[&ViewSample],
    language: Language,
) {
    let Some((index, signal)) = widget
        .signals
        .first()
        .and_then(|id| signal_index(signals, id))
        .map(|index| (index, &signals[index]))
    else {
        ui.label("No signal selected.");
        return;
    };
    let value = latest(samples, index);
    let active = value.is_some_and(|value| value.abs() > f64::EPSILON);
    ui.horizontal(|ui| {
        let color = if active {
            kit::SemanticPalette::from_visuals(ui.visuals()).success
        } else {
            ui.visuals().weak_text_color()
        };
        ui.colored_label(color, "●");
        ui.label(egui::RichText::new(&signal.label).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(value.map_or_else(|| "—".into(), format_number));
        });
    });
    ui.label(
        egui::RichText::new(if active {
            language.t("ACTIVE", "激活")
        } else {
            language.t("INACTIVE", "未激活")
        })
        .small()
        .color(ui.visuals().weak_text_color()),
    );
}

pub(super) fn bars_widget(
    ui: &mut egui::Ui,
    widget: &ViewWidget,
    signals: &[ViewSignal],
    samples: &[&ViewSample],
    _language: Language,
) {
    let selected: Vec<_> = widget
        .signals
        .iter()
        .filter_map(|id| signal_index(signals, id))
        .collect();
    if selected.is_empty() {
        ui.label("No signal selected.");
        return;
    }
    let (response, painter) = ui.allocate_painter(
        egui::vec2(ui.available_width().max(180.), 150.),
        egui::Sense::hover(),
    );
    let rect = response.rect.shrink2(egui::vec2(8., 8.));
    let baseline = rect.bottom() - 24.;
    let height = (baseline - rect.top() - 8.).max(20.);
    painter.line_segment(
        [
            egui::pos2(rect.left(), baseline),
            egui::pos2(rect.right(), baseline),
        ],
        egui::Stroke::new(1_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
    );
    let step = rect.width() / selected.len() as f32;
    for (slot, index) in selected.into_iter().enumerate() {
        let signal = &signals[index];
        let bounds = metric_bounds(signal, samples, index);
        let value = latest(samples, index);
        let x = rect.left() + step * (slot as f32 + 0.5);
        let half = (step * 0.24).min(22.);
        if let Some(value) = value {
            let y = baseline - fraction(value, bounds) * height;
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(x - half, y.min(baseline)),
                    egui::pos2(x + half, y.max(baseline)),
                ),
                2.,
                Color32::from_rgb(signal.color[0], signal.color[1], signal.color[2]),
            );
        }
        painter.text(
            egui::pos2(x, baseline + 3.),
            egui::Align2::CENTER_TOP,
            &signal.label,
            egui::FontId::proportional(9.),
            ui.visuals().weak_text_color(),
        );
        painter.text(
            egui::pos2(x, rect.top()),
            egui::Align2::CENTER_TOP,
            value.map_or_else(|| "—".into(), format_number),
            egui::FontId::monospace(10.),
            ui.visuals().text_color(),
        );
    }
}

pub(super) fn table_widget(
    ui: &mut egui::Ui,
    widget: &ViewWidget,
    signals: &[ViewSignal],
    samples: &[&ViewSample],
    language: Language,
) {
    egui::Grid::new(format!(
        "widget-table-{}",
        widget.title.as_deref().unwrap_or("view")
    ))
    .num_columns(4)
    .striped(true)
    .show(ui, |ui| {
        ui.label(
            egui::RichText::new(language.t("Signal", "信号"))
                .small()
                .strong(),
        );
        ui.label(
            egui::RichText::new(language.t("Current", "当前"))
                .small()
                .strong(),
        );
        ui.label(
            egui::RichText::new(language.t("Range", "范围"))
                .small()
                .strong(),
        );
        ui.label(
            egui::RichText::new(language.t("Unit", "单位"))
                .small()
                .strong(),
        );
        ui.end_row();
        for id in &widget.signals {
            let Some(index) = signal_index(signals, id) else {
                continue;
            };
            let signal = &signals[index];
            let bounds = metric_bounds(signal, samples, index);
            ui.label(&signal.label);
            ui.label(latest(samples, index).map_or_else(|| "—".into(), format_number));
            ui.label(format!(
                "{} … {}",
                format_number(bounds[0]),
                format_number(bounds[1])
            ));
            ui.label(&signal.unit);
            ui.end_row();
        }
    });
}

fn arc_points(
    center: egui::Pos2,
    radius: f32,
    start: f32,
    end: f32,
    steps: usize,
) -> Vec<egui::Pos2> {
    (0..=steps)
        .map(|step| {
            let angle = start + (end - start) * step as f32 / steps as f32;
            egui::pos2(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            )
        })
        .collect()
}
