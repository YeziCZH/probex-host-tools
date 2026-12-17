// SPDX-License-Identifier: BSD-3-Clause

use super::super::*;
use super::mission_widgets::{format_millis, DashboardData};
use crate::mission_control::{ViewWidget, ViewWidgetKind};

pub(super) fn event_widget(
    ui: &mut egui::Ui,
    widget: &ViewWidget,
    data: &DashboardData<'_>,
    language: Language,
) {
    let end_ms = widget
        .window_ms
        .map(|_| {
            data.samples
                .last()
                .map_or(data.end_ms, |sample| sample.time_ms)
        })
        .unwrap_or(data.end_ms);
    let start_ms = widget
        .window_ms
        .map(|window| end_ms - f64::from(window))
        .unwrap_or(data.start_ms);
    let visible_trace: Vec<_> = data
        .trace
        .iter()
        .filter(|span| clipped_span(span.start_ms, span.end_ms, start_ms, end_ms).is_some())
        .collect();
    if visible_trace.is_empty() {
        no_event_data(ui, language);
        return;
    }
    if widget.kind == ViewWidgetKind::Events {
        for span in visible_trace.iter().rev().take(10) {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{} · {}",
                        format_millis(span.start_ms),
                        span.lane
                    ))
                    .small()
                    .color(ui.visuals().weak_text_color()),
                );
                ui.label(&span.label);
            });
        }
        return;
    }

    let mut lanes = Vec::new();
    for span in &visible_trace {
        if !lanes.contains(&span.lane) {
            lanes.push(span.lane.clone());
        }
    }
    let (response, painter) = ui.allocate_painter(
        egui::vec2(ui.available_width().max(220.), 160.),
        egui::Sense::hover(),
    );
    let rect = response.rect.shrink2(egui::vec2(48., 12.));
    if lanes.is_empty() || rect.width() <= 1. || rect.height() <= 1. {
        no_event_data(ui, language);
        return;
    }
    let row_height = rect.height() / lanes.len() as f32;
    let span_ms = (end_ms - start_ms).max(0.001);
    for (lane_index, lane) in lanes.iter().enumerate() {
        let y = rect.top() + row_height * (lane_index as f32 + 0.5);
        painter.text(
            egui::pos2(rect.left() - 6., y),
            egui::Align2::RIGHT_CENTER,
            lane,
            egui::FontId::proportional(9.),
            ui.visuals().weak_text_color(),
        );
        painter.line_segment(
            [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
            egui::Stroke::new(1_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
        );
    }
    for (index, span) in visible_trace.iter().enumerate() {
        let Some(lane_index) = lanes.iter().position(|lane| lane == &span.lane) else {
            continue;
        };
        let Some((start, end)) = clipped_span(span.start_ms, span.end_ms, start_ms, end_ms) else {
            continue;
        };
        let x0 = rect.left() + ((start - start_ms) / span_ms) as f32 * rect.width();
        let x1 = rect.left() + ((end - start_ms) / span_ms) as f32 * rect.width();
        let y = rect.top() + row_height * (lane_index as f32 + 0.5);
        let color = Color32::from_rgb(
            [64, 255, 51, 210, 255, 66][index % 6],
            [149, 134, 196, 109, 205, 205][index % 6],
            [255, 76, 143, 255, 74, 220][index % 6],
        );
        painter.line_segment(
            [egui::pos2(x0, y), egui::pos2(x1, y)],
            egui::Stroke::new(5_f32, color),
        );
    }
    painter.text(
        egui::pos2(rect.left(), rect.bottom() + 4.),
        egui::Align2::LEFT_TOP,
        data.clock_id.unwrap_or("trace"),
        egui::FontId::monospace(9.),
        ui.visuals().weak_text_color(),
    );
}

fn clipped_span(start: f64, end: f64, window_start: f64, window_end: f64) -> Option<(f64, f64)> {
    if end < window_start || start > window_end {
        return None;
    }
    Some((
        start.clamp(window_start, window_end),
        end.clamp(window_start, window_end),
    ))
}

pub(super) fn snapshot_widget(
    ui: &mut egui::Ui,
    kind: ViewWidgetKind,
    data: &DashboardData<'_>,
    language: Language,
) {
    let Some(snapshot) = data.snapshot else {
        ui.label(language.t(
            "Debug snapshots are not included in this view stream.",
            "此视图流没有附带调试快照。",
        ));
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(&snapshot.core_id)
                .strong()
                .color(ui.visuals().hyperlink_color),
        );
        if let Some(stop_id) = snapshot.stop_id {
            ui.label(
                egui::RichText::new(format!("stop #{stop_id}"))
                    .small()
                    .color(ui.visuals().weak_text_color()),
            );
        }
    });
    if kind == ViewWidgetKind::CallStack {
        for frame in snapshot.frames.iter().take(12) {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&frame.pc).monospace());
                ui.label(&frame.function);
                if let Some(file) = &frame.file {
                    ui.label(
                        egui::RichText::new(match frame.line {
                            Some(line) => format!("{file}:{line}"),
                            None => file.clone(),
                        })
                        .small()
                        .color(ui.visuals().weak_text_color()),
                    );
                }
            });
        }
    } else if snapshot.exception.is_empty() {
        ui.label(language.t("No exception fields.", "没有异常字段。"));
    } else {
        egui::Grid::new("snapshot-exception")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                for field in &snapshot.exception {
                    ui.label(&field.label);
                    ui.label(&field.value);
                    ui.end_row();
                }
            });
    }
}

fn no_event_data(ui: &mut egui::Ui, language: Language) {
    ui.label(language.t(
        "No event payload is present in this ViewBatch.",
        "此 ViewBatch 没有事件数据。",
    ));
    ui.label(
        egui::RichText::new(language.t(
            "Event and fault snapshots will appear here when the view publishes a trace.",
            "当视图发布 trace 后，事件和故障快照会显示在这里。",
        ))
        .small()
        .color(ui.visuals().weak_text_color()),
    );
}

#[cfg(test)]
mod tests {
    use super::clipped_span;

    #[test]
    fn timeline_clips_overlaps_and_rejects_out_of_window_spans() {
        assert_eq!(clipped_span(10.0, 20.0, 0.0, 100.0), Some((10.0, 20.0)));
        assert_eq!(clipped_span(-10.0, 20.0, 0.0, 100.0), Some((0.0, 20.0)));
        assert_eq!(clipped_span(90.0, 120.0, 0.0, 100.0), Some((90.0, 100.0)));
        assert_eq!(clipped_span(-20.0, -1.0, 0.0, 100.0), None);
        assert_eq!(clipped_span(101.0, 120.0, 0.0, 100.0), None);
    }
}
