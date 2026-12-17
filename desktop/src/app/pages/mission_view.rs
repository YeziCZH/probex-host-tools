// SPDX-License-Identifier: BSD-3-Clause

use super::super::*;
use super::mission_widgets::DashboardData;
use crate::mission_control::{ViewWidget, ViewWidgetKind};

impl App {
    pub(crate) fn view(&mut self, ui: &mut egui::Ui) {
        let l = self.prefs.language;
        if self.mission.view_id.is_some() {
            kit::page_header(
                ui,
                l.t("Live View", "实时视图"),
                l.t(
                    "Real-time variable oscilloscope for Arm and RISC-V targets.",
                    "面向 Arm 与 RISC-V 目标的实时变量示波器。",
                ),
                |ui| {
                    kit::segmented(
                        ui,
                        &mut self.direct_watch.show_local,
                        &[
                            (false, l.t("AI View", "AI 视图")),
                            (true, l.t("Direct Watch", "本地实时采样")),
                        ],
                    );
                },
            );
        } else {
            kit::page_title(
                ui,
                l.t("Live View", "实时视图"),
                l.t(
                    "Real-time variable oscilloscope for Arm and RISC-V targets.",
                    "面向 Arm 与 RISC-V 目标的实时变量示波器。",
                ),
            );
        }
        if self.direct_watch.show_local || self.mission.view_id.is_none() {
            self.direct_watch_ui(ui);
            return;
        }
        self.view_toolbar(ui, l);
        if self.mission.view_samples.len() < 2 {
            ui.label(l.t(
                "Waiting for view samples from probexd.",
                "等待来自 probexd 的视图采样。",
            ));
            return;
        }

        let mission = &self.mission;
        let Some((start_ms, end_ms)) = visible_range(mission) else {
            return;
        };
        let span_ms = (end_ms - start_ms).max(0.001);
        let mut all_samples: Vec<_> = mission.view_samples.iter().collect();
        if !all_samples.is_sorted_by(|a, b| a.time_ms <= b.time_ms) {
            all_samples.sort_by(|a, b| a.time_ms.total_cmp(&b.time_ms));
        }
        let visible: Vec<_> = all_samples
            .iter()
            .copied()
            .filter(|sample| sample.time_ms >= start_ms && sample.time_ms <= end_ms)
            .collect();
        if visible.is_empty() {
            ui.label(l.t(
                "No samples in the selected time window. Follow live or move the window.",
                "当前时间窗口没有采样，请切回实时或移动窗口。",
            ));
            return;
        }

        let mut signals = mission.view_signals.clone();
        if signals.is_empty() {
            signals.push(crate::mission_control::ViewSignal {
                id: "signal0".into(),
                label: l.t("Sample", "采样").into(),
                unit: String::new(),
                color: [64, 149, 255],
                range: None,
            });
        }
        if !mission.view_rows.is_empty() {
            ui.label(egui::RichText::new(&mission.view_title).size(18.).strong());
            ui.add_space(4.);
            self.dashboard(
                ui,
                &mission.view_rows,
                &signals,
                DashboardData {
                    samples: &visible,
                    all_samples: &all_samples,
                    trace: &mission.view_trace,
                    snapshot: mission.view_snapshot.as_ref(),
                    clock_id: mission.view_clock_id.as_deref(),
                    start_ms,
                    end_ms,
                },
            );
            return;
        }
        let readouts = signal_readouts(&signals, &visible);
        let title = mission.view_title.clone();

        kit::card(ui, &title, |ui| {
            ui.horizontal_wrapped(|ui| {
                kit::status(
                    ui,
                    if mission.view_follow_live {
                        l.t("Following live", "跟随实时")
                    } else {
                        l.t("Paused", "已暂停")
                    },
                    if mission.view_follow_live {
                        kit::SemanticPalette::from_visuals(ui.visuals()).success
                    } else {
                        ui.visuals().weak_text_color()
                    },
                );
                ui.label(format!(
                    "{} {}",
                    visible.len(),
                    l.t("visible samples", "个可见采样")
                ));
                ui.label(format!("{} {:.3} ms", l.t("window", "窗口"), span_ms));
                if let Some(view_id) = mission.view_id {
                    ui.label(format!("#{view_id}"));
                }
            });
            ui.add_space(5.);
            for row in readouts.chunks(4) {
                ui.horizontal(|ui| {
                    let width = (ui.available_width() / row.len() as f32).max(150.);
                    for readout in row {
                        ui.allocate_ui_with_layout(
                            egui::vec2(width - 8., 64.),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.horizontal(|ui| {
                                    let color = Color32::from_rgb(
                                        readout.signal.color[0],
                                        readout.signal.color[1],
                                        readout.signal.color[2],
                                    );
                                    ui.colored_label(color, "●");
                                    ui.add(egui::Label::new(
                                        egui::RichText::new(&readout.signal.label).strong(),
                                    ));
                                });
                                ui.label(egui::RichText::new(format_readout(readout, l)).small());
                            },
                        );
                    }
                });
            }
        });

        let plot = [vec![ViewWidget {
            kind: ViewWidgetKind::Waveform,
            title: Some(l.t("Waveform", "波形").to_owned()),
            signals: signals.iter().map(|signal| signal.id.clone()).collect(),
            window_ms: None,
            span: 1,
        }]];
        self.dashboard(
            ui,
            &plot,
            &signals,
            DashboardData {
                samples: &visible,
                all_samples: &all_samples,
                trace: &mission.view_trace,
                snapshot: mission.view_snapshot.as_ref(),
                clock_id: mission.view_clock_id.as_deref(),
                start_ms,
                end_ms,
            },
        );

        let last = visible
            .last()
            .map(|sample| sample.time_ms)
            .unwrap_or(end_ms);
        let buffered_ms = last
            - mission
                .view_samples
                .front()
                .map_or(last, |sample| sample.time_ms);
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "{} {}",
                mission.view_samples.len(),
                l.t("samples", "采样")
            ));
            ui.label(format!("{} {}", visible.len(), l.t("visible", "可见")));
            ui.label(format!("{} {}", l.t("latest", "最新"), format_time(last)));
            ui.label(format!(
                "{} {}",
                l.t("buffer", "缓存"),
                format_time(buffered_ms)
            ));
        });
    }

    fn view_toolbar(&mut self, ui: &mut egui::Ui, l: Language) {
        let latest = self
            .mission
            .view_samples
            .back()
            .map(|sample| sample.time_ms);
        let current_span = self
            .mission
            .view_window_ms
            .or_else(|| {
                let first = self.mission.view_samples.front()?.time_ms;
                latest.map(|last| (last - first).max(1.))
            })
            .unwrap_or(1_000.);
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(
                    self.mission.view_follow_live,
                    l.t("Follow live", "跟随实时"),
                )
                .clicked()
            {
                self.mission.view_follow_live = true;
                self.mission.view_end_ms = None;
            }
            if ui.button(l.t("Pause", "暂停")).clicked() {
                if let Some(latest) = latest {
                    self.mission.view_window_ms =
                        Some(self.mission.view_window_ms.unwrap_or(current_span.max(1.)));
                    self.mission.view_follow_live = false;
                    self.mission.view_end_ms = Some(latest);
                }
            }
            ui.separator();
            if ui
                .selectable_label(self.mission.view_window_ms.is_none(), l.t("All", "全部"))
                .clicked()
            {
                self.mission.view_window_ms = None;
                self.mission.view_follow_live = true;
                self.mission.view_end_ms = None;
            }
            for span in [10_000., 1_000., 250., 50., 10.] {
                let selected = self
                    .mission
                    .view_window_ms
                    .is_some_and(|current| (current - span).abs() < 0.5);
                let label = format_span(span);
                if ui.selectable_label(selected, label).clicked() {
                    self.mission.view_window_ms = Some(span);
                    self.mission.view_follow_live = true;
                    self.mission.view_end_ms = None;
                }
            }
            if ui.small_button("−").clicked() {
                self.mission.view_window_ms = Some((current_span * 2.).min(60_000.));
                self.mission.view_follow_live = true;
                self.mission.view_end_ms = None;
            }
            if ui.small_button("+").clicked() {
                self.mission.view_window_ms = Some((current_span * 0.5).max(1.));
                self.mission.view_follow_live = true;
                self.mission.view_end_ms = None;
            }
            if ui.small_button("◀").clicked() {
                self.mission.view_window_ms =
                    Some(self.mission.view_window_ms.unwrap_or(current_span.max(1.)));
                self.mission.view_follow_live = false;
                self.mission.view_end_ms = Some(
                    self.mission.view_end_ms.or(latest).unwrap_or(current_span)
                        - current_span * 0.5,
                );
            }
            if ui.small_button("▶").clicked() {
                self.mission.view_window_ms =
                    Some(self.mission.view_window_ms.unwrap_or(current_span.max(1.)));
                self.mission.view_follow_live = false;
                self.mission.view_end_ms =
                    Some(self.mission.view_end_ms.or(latest).unwrap_or(0.) + current_span * 0.5);
            }
        });
    }
}

fn visible_range(mission: &crate::mission_control::MissionControlState) -> Option<(f64, f64)> {
    let first = mission.view_samples.front()?.time_ms;
    let latest = mission.view_samples.back()?.time_ms;
    let Some(window) = mission.view_window_ms else {
        return Some((first, latest.max(first + 0.001)));
    };
    let end = if mission.view_follow_live {
        latest
    } else {
        mission.view_end_ms.unwrap_or(latest)
    };
    Some(((end - window).min(end - 0.001), end))
}

fn signal_readouts<'a>(
    signals: &'a [crate::mission_control::ViewSignal],
    samples: &[&crate::mission_control::ViewSample],
) -> Vec<SignalReadout<'a>> {
    signals
        .iter()
        .enumerate()
        .map(|(index, signal)| {
            let mut min = f64::INFINITY;
            let mut max = f64::NEG_INFINITY;
            let mut current = None;
            for sample in samples {
                if let Some(value) = sample.values.get(index).copied().flatten() {
                    if value.is_finite() {
                        min = min.min(value);
                        max = max.max(value);
                        current = Some(value);
                    }
                }
            }
            SignalReadout {
                signal,
                current,
                min: min.is_finite().then_some(min),
                max: max.is_finite().then_some(max),
            }
        })
        .collect()
}

struct SignalReadout<'a> {
    signal: &'a crate::mission_control::ViewSignal,
    current: Option<f64>,
    min: Option<f64>,
    max: Option<f64>,
}

fn format_readout(readout: &SignalReadout<'_>, language: Language) -> String {
    let current = readout.current.map_or_else(
        || "—".into(),
        |value| format_value(value, &readout.signal.unit),
    );
    let bounds = match (readout.min, readout.max) {
        (Some(min), Some(max)) => format!(
            "{} {} … {}",
            language.t("observed", "实测"),
            format_value(min, ""),
            format_value(max, &readout.signal.unit)
        ),
        _ => format!("{} —", language.t("observed", "实测")),
    };
    let configured = readout
        .signal
        .range
        .map(|[min, max]| {
            format!(
                "{} {} … {}",
                language.t("limits", "限值"),
                format_value(min, &readout.signal.unit),
                format_value(max, &readout.signal.unit)
            )
        })
        .unwrap_or_default();
    if configured.is_empty() {
        format!("{} {current} · {bounds}", language.t("now", "当前"))
    } else {
        format!(
            "{} {current} · {bounds} · {configured}",
            language.t("now", "当前")
        )
    }
}

fn format_span(ms: f64) -> String {
    if ms >= 1000. {
        format!("{} s", ms / 1000.)
    } else {
        format!("{ms:.0} ms")
    }
}

fn format_time(ms: f64) -> String {
    if ms.abs() >= 1000. {
        format!("{:.2} s", ms / 1000.)
    } else {
        format!("{ms:.1} ms")
    }
}

fn format_value(value: f64, unit: &str) -> String {
    let text = if value.abs() >= 1000. {
        format!("{value:.2}")
    } else if value.abs() >= 1. {
        format!("{value:.3}")
    } else {
        format!("{value:.4}")
    };
    if unit.is_empty() {
        text
    } else {
        format!("{text} {unit}")
    }
}
