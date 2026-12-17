// SPDX-License-Identifier: BSD-3-Clause

mod charts;
mod gauges;

use self::{charts::*, gauges::*};
use super::super::*;
use super::mission_events::{event_widget, snapshot_widget};
use crate::mission_control::{
    ViewSample, ViewSignal, ViewSnapshot, ViewTraceSpan, ViewWidget, ViewWidgetKind,
};

pub(crate) struct DashboardData<'a> {
    pub samples: &'a [&'a ViewSample],
    pub all_samples: &'a [&'a ViewSample],
    pub trace: &'a [ViewTraceSpan],
    pub snapshot: Option<&'a ViewSnapshot>,
    pub clock_id: Option<&'a str>,
    pub start_ms: f64,
    pub end_ms: f64,
}

impl App {
    pub(crate) fn dashboard(
        &self,
        ui: &mut egui::Ui,
        rows: &[Vec<ViewWidget>],
        signals: &[ViewSignal],
        data: DashboardData<'_>,
    ) {
        for row in rows {
            let total_span: f32 = row.iter().map(|widget| widget.span as f32).sum();
            let available = ui.available_width();
            let gaps = ui.spacing().item_spacing.x * row.len().saturating_sub(1) as f32;
            ui.horizontal(|ui| {
                for widget in row {
                    let width =
                        ((available - gaps) * widget.span as f32 / total_span.max(1.)).max(150.);
                    let height = widget_height(widget.kind);
                    ui.allocate_ui_with_layout(
                        egui::vec2(width, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(width);
                            self.dashboard_widget(ui, widget, signals, &data);
                        },
                    );
                }
            });
            ui.add_space(6.);
        }
    }

    fn dashboard_widget(
        &self,
        ui: &mut egui::Ui,
        widget: &ViewWidget,
        signals: &[ViewSignal],
        data: &DashboardData<'_>,
    ) {
        let l = self.prefs.language;
        let samples = data.samples;
        let start_ms = data.start_ms;
        let end_ms = data.end_ms;
        let title = widget_title(widget, signals, l);
        kit::card(ui, &title, |ui| match widget.kind {
            ViewWidgetKind::Number => number_widget(ui, widget, signals, samples, l),
            ViewWidgetKind::Gauge => gauge_widget(ui, widget, signals, samples),
            ViewWidgetKind::Progress => progress_widget(ui, widget, signals, samples),
            ViewWidgetKind::Bars => bars_widget(ui, widget, signals, samples, l),
            ViewWidgetKind::Trend | ViewWidgetKind::Waveform => time_chart_widget(
                ui,
                widget,
                signals,
                data.all_samples,
                start_ms,
                end_ms,
                false,
                l,
            ),
            ViewWidgetKind::Digital => time_chart_widget(
                ui,
                widget,
                signals,
                data.all_samples,
                start_ms,
                end_ms,
                true,
                l,
            ),
            ViewWidgetKind::Xy => xy_widget(ui, widget, signals, samples, l),
            ViewWidgetKind::Status => status_widget(ui, widget, signals, samples, l),
            ViewWidgetKind::Table => table_widget(ui, widget, signals, samples, l),
            ViewWidgetKind::Timeline | ViewWidgetKind::Events => {
                event_widget(ui, widget, data, l);
            }
            ViewWidgetKind::CallStack | ViewWidgetKind::Exception => {
                snapshot_widget(ui, widget.kind, data, l);
            }
            ViewWidgetKind::Unknown => {
                ui.label(l.t(
                    "Unknown widget type; showing the latest signal readings.",
                    "未知控件类型，显示最新信号读数。",
                ));
                table_widget(ui, widget, signals, samples, l);
            }
        });
    }
}

fn widget_height(kind: ViewWidgetKind) -> f32 {
    match kind {
        ViewWidgetKind::Gauge => 205.,
        ViewWidgetKind::Progress | ViewWidgetKind::Status | ViewWidgetKind::Number => 125.,
        ViewWidgetKind::Bars | ViewWidgetKind::Table => 205.,
        ViewWidgetKind::Trend | ViewWidgetKind::Waveform | ViewWidgetKind::Digital => 280.,
        ViewWidgetKind::Xy | ViewWidgetKind::Timeline | ViewWidgetKind::Events => 260.,
        ViewWidgetKind::CallStack | ViewWidgetKind::Exception => 240.,
        ViewWidgetKind::Unknown => 205.,
    }
}

fn widget_title(widget: &ViewWidget, signals: &[ViewSignal], language: Language) -> String {
    if let Some(title) = widget
        .title
        .as_ref()
        .filter(|title| !title.trim().is_empty())
    {
        return title.clone();
    }
    if let Some(index) = widget
        .signals
        .first()
        .and_then(|id| signal_index(signals, id))
    {
        return signals[index].label.clone();
    }
    match widget.kind {
        ViewWidgetKind::Number => language.t("Value", "数值").into(),
        ViewWidgetKind::Gauge => language.t("Gauge", "仪表").into(),
        ViewWidgetKind::Progress => language.t("Progress", "进度").into(),
        ViewWidgetKind::Bars => language.t("Channels", "通道").into(),
        ViewWidgetKind::Trend => language.t("Trend", "趋势").into(),
        ViewWidgetKind::Waveform => language.t("Waveform", "波形").into(),
        ViewWidgetKind::Digital => language.t("Digital timing", "数字时序").into(),
        ViewWidgetKind::Xy => "XY".into(),
        ViewWidgetKind::Status => language.t("Status", "状态").into(),
        ViewWidgetKind::Table => language.t("Readings", "读数").into(),
        ViewWidgetKind::Timeline => language.t("Timeline", "时间线").into(),
        ViewWidgetKind::Events => language.t("Events", "事件").into(),
        ViewWidgetKind::CallStack => language.t("Call stack", "调用栈").into(),
        ViewWidgetKind::Exception => language.t("Exception", "异常").into(),
        ViewWidgetKind::Unknown => language.t("Widget", "控件").into(),
    }
}

fn signal_index(signals: &[ViewSignal], id: &str) -> Option<usize> {
    signals.iter().position(|signal| signal.id == id)
}

fn latest(samples: &[&ViewSample], index: usize) -> Option<f64> {
    samples
        .iter()
        .rev()
        .find_map(|sample| sample.values.get(index).copied().flatten())
        .filter(|value| value.is_finite())
}

fn observed_bounds(samples: &[&ViewSample], index: usize) -> Option<[f64; 2]> {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for sample in samples {
        if let Some(value) = sample.values.get(index).copied().flatten() {
            if value.is_finite() {
                min = min.min(value);
                max = max.max(value);
            }
        }
    }
    (min.is_finite() && max.is_finite()).then_some([min, max])
}

fn metric_bounds(signal: &ViewSignal, samples: &[&ViewSample], index: usize) -> [f64; 2] {
    let bounds = signal.range.unwrap_or_else(|| {
        observed_bounds(samples, index).unwrap_or_else(|| {
            let value = latest(samples, index).unwrap_or(0.);
            [value - 1., value + 1.]
        })
    });
    if (bounds[1] - bounds[0]).abs() < f64::EPSILON {
        [bounds[0] - 1., bounds[1] + 1.]
    } else {
        bounds
    }
}

fn fraction(value: f64, [min, max]: [f64; 2]) -> f32 {
    if (max - min).abs() < f64::EPSILON {
        0.
    } else {
        ((value - min) / (max - min)).clamp(0., 1.) as f32
    }
}

fn format_number(value: f64) -> String {
    if value.abs() >= 1000. {
        format!("{value:.1}")
    } else if value.abs() >= 1. {
        format!("{value:.2}")
    } else {
        format!("{value:.3}")
    }
}

pub(super) fn format_millis(ms: f64) -> String {
    if ms.abs() >= 1000. {
        format!("{:.2} s", ms / 1000.)
    } else {
        format!("{ms:.0} ms")
    }
}
