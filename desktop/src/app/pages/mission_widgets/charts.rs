// SPDX-License-Identifier: BSD-3-Clause

use super::*;

mod envelope;

#[allow(clippy::too_many_arguments)]
pub(super) fn time_chart_widget(
    ui: &mut egui::Ui,
    widget: &ViewWidget,
    signals: &[ViewSignal],
    samples: &[&ViewSample],
    start_ms: f64,
    end_ms: f64,
    digital: bool,
    l: Language,
) {
    use crate::app::pages::live_view_setup::oscilloscope::{channel_value, measurement, ScopeView};
    let indices = widget
        .signals
        .iter()
        .filter_map(|id| signal_index(signals, id))
        .collect::<Vec<_>>();
    if indices.is_empty() {
        ui.label(l.t("No signal selected.", "未选信号。"));
        return;
    }
    let id = ui.next_auto_id().with("scope");
    let mut scope = ui
        .ctx()
        .data(|data| data.get_temp::<ScopeView>(id))
        .unwrap_or_default();
    let bounds = samples
        .first()
        .zip(samples.last())
        .map_or([start_ms, end_ms], |(first, last)| {
            [first.time_ms.min(start_ms), last.time_ms.max(end_ms)]
        });
    let requested = widget
        .window_ms
        .map(|window| [end_ms - f64::from(window), end_ms])
        .unwrap_or([start_ms, end_ms]);
    ui.horizontal_wrapped(|ui| {
        for &index in &indices {
            let signal = &signals[index];
            let enabled = !scope.hidden.contains(&signal.id);
            let label = egui::RichText::new(&signal.label).color(if enabled {
                signal_color(signal)
            } else {
                ui.visuals().weak_text_color()
            });
            if ui.selectable_label(enabled, label).clicked() {
                if enabled {
                    scope.hidden.insert(signal.id.clone());
                } else {
                    scope.hidden.remove(&signal.id);
                }
            }
        }
        ui.checkbox(&mut scope.measuring, l.t("Cursors", "双游标"));
        if !digital {
            ui.checkbox(&mut scope.normalize, l.t("Normalize", "归一化"));
        }
        if scope.range.is_some() && ui.button(l.t("Follow live", "跟随实时")).clicked() {
            scope.range = None;
        }
    });
    let selected = indices
        .into_iter()
        .filter(|&index| !scope.hidden.contains(&signals[index].id))
        .collect::<Vec<_>>();
    let (response, painter) = ui.allocate_painter(
        egui::vec2(ui.available_width().max(110.), 184.),
        egui::Sense::click_and_drag(),
    );
    let plot = egui::Rect::from_min_max(
        response.rect.left_top() + egui::vec2(46., 6.),
        response.rect.right_bottom() - egui::vec2(12., 23.),
    );
    if plot.width() <= 1. || plot.height() <= 1. {
        return;
    }
    let [start, end] = scope
        .range
        .filter(|[a, b]| *a < bounds[1] && *b > bounds[0])
        .unwrap_or(requested);
    let end = end.max(start + 0.001);
    let marker = scope.interact(ui, &response, plot, bounds, [start, end]);
    let span = end - start;
    let window = &samples[samples.partition_point(|sample| sample.time_ms < start)
        ..samples.partition_point(|sample| sample.time_ms <= end)];
    let ranges = selected
        .iter()
        .map(|&index| metric_bounds(&signals[index], window, index))
        .collect::<Vec<_>>();
    let y_range = if digital {
        [-0.15, 1.15]
    } else if scope.normalize {
        [0., 100.]
    } else if ranges.is_empty() {
        [0., 1.]
    } else {
        let lo = ranges
            .iter()
            .map(|range| range[0])
            .fold(f64::INFINITY, f64::min);
        let hi = ranges
            .iter()
            .map(|range| range[1])
            .fold(f64::NEG_INFINITY, f64::max);
        let pad = (hi - lo).max(0.001) * 0.06;
        [lo - pad, hi + pad]
    };
    let x = |time| plot.left() + ((time - start) / span) as f32 * plot.width();
    let y = |value| plot.bottom() - fraction(value, y_range) * plot.height();
    let visuals = ui.visuals();
    let muted = visuals.weak_text_color();
    let grid = egui::Stroke::new(
        1_f32,
        visuals
            .widgets
            .noninteractive
            .bg_stroke
            .color
            .linear_multiply(0.5),
    );
    painter.rect_filled(plot, 2., visuals.extreme_bg_color);
    painter.rect_stroke(plot, 2., grid, egui::StrokeKind::Inside);
    for step in 0..=4 {
        let part = f64::from(step) / 4.;
        let time = start + part * span;
        painter.vline(x(time), plot.y_range(), grid);
        painter.text(
            egui::pos2(x(time), plot.bottom() + 3.),
            egui::Align2::CENTER_TOP,
            format_millis(time - start),
            egui::FontId::monospace(9.),
            muted,
        );
        let value = y_range[0] + (y_range[1] - y_range[0]) * part;
        painter.hline(plot.x_range(), y(value), grid);
        painter.text(
            egui::pos2(plot.left() - 4., y(value)),
            egui::Align2::RIGHT_CENTER,
            if scope.normalize {
                format!("{value:.0}%")
            } else {
                format_number(value)
            },
            egui::FontId::monospace(9.),
            muted,
        );
    }
    let clipped = painter.with_clip_rect(plot);
    let buckets = (!digital).then(|| envelope::bucket_ranges(window, start, span, plot.width()));
    for (&index, range) in selected.iter().zip(ranges) {
        let color = signal_color(&signals[index]);
        let point = |time, raw| {
            let value = if scope.normalize && !digital {
                crate::app::pages::live_view_setup::oscilloscope::normalized(raw, range)
            } else {
                raw
            };
            egui::pos2(x(time), y(value))
        };
        let stroke = egui::Stroke::new(1.3_f32, color);
        if let Some(buckets) = &buckets {
            envelope::draw_envelope(&clipped, window, buckets, index, point, stroke);
        } else {
            let entries = window.iter().map(|sample| {
                let raw = sample.values.get(index).copied().flatten()?;
                Some(point(sample.time_ms, raw))
            });
            draw_digital(&clipped, entries, stroke);
        }
    }
    for (cursor, time) in scope.cursors.iter().enumerate() {
        if let Some(time) = time.filter(|time| scope.measuring && (start..=end).contains(time)) {
            let color = kit::SemanticPalette::from_visuals(visuals).warning;
            painter.vline(x(time), plot.y_range(), egui::Stroke::new(1.4_f32, color));
            painter.text(
                egui::pos2(x(time) + 3., plot.top() + 2.),
                egui::Align2::LEFT_TOP,
                if cursor == 0 { "A" } else { "B" },
                egui::FontId::monospace(11.),
                color,
            );
        }
    }
    if let Some((pos, time)) = marker {
        clipped.vline(pos.x, plot.y_range(), egui::Stroke::new(1_f32, muted));
        clipped.hline(plot.x_range(), pos.y, egui::Stroke::new(1_f32, muted));
        let readings = selected
            .iter()
            .filter_map(|&index| {
                channel_value(samples, time, index).map(|value| {
                    format!(
                        "{}  {value:.5} {}",
                        signals[index].label, signals[index].unit
                    )
                })
            })
            .collect::<Vec<_>>();
        let mut label = format!("t = {time:.3} ms");
        for reading in readings {
            label.push('\n');
            label.push_str(&reading);
        }
        let galley =
            painter.layout_no_wrap(label, egui::FontId::monospace(11.), visuals.text_color());
        let place = egui::pos2(
            (pos.x + 9.).min((plot.right() - galley.size().x - 9.).max(plot.left())),
            plot.top() + 7.,
        );
        painter.rect_filled(
            egui::Rect::from_min_size(place, galley.size()).expand(4.),
            3.,
            visuals.window_fill,
        );
        painter.galley(place, galley, visuals.text_color());
    }
    if scope.measuring {
        if let [Some(a), Some(b)] = scope.cursors {
            let (dt, frequency, _) = measurement(a, b, 0., 0.);
            ui.horizontal_wrapped(|ui| {
                ui.monospace(format!("Δt {dt:.3} ms"));
                if let Some(hz) = frequency {
                    ui.monospace(format!("f {hz:.3} Hz"));
                }
                for &index in &selected {
                    if let Some((a, b)) =
                        channel_value(samples, a, index).zip(channel_value(samples, b, index))
                    {
                        ui.monospace(format!(
                            "{} · A {a:.4} · B {b:.4} · Δy {:.4}",
                            signals[index].label,
                            b - a
                        ));
                    }
                }
            });
        } else {
            ui.weak(l.t("Left click A · Right click B", "左键放置 A · 右键放置 B"));
        }
    }
    ui.ctx().data_mut(|data| data.insert_temp(id, scope));
}

fn signal_color(signal: &ViewSignal) -> Color32 {
    Color32::from_rgb(signal.color[0], signal.color[1], signal.color[2])
}

pub(super) fn xy_widget(
    ui: &mut egui::Ui,
    widget: &ViewWidget,
    signals: &[ViewSignal],
    samples: &[&ViewSample],
    language: Language,
) {
    let selected: Vec<_> = widget
        .signals
        .iter()
        .filter_map(|id| signal_index(signals, id))
        .collect();
    if selected.len() < 2 {
        ui.label(language.t("XY needs two signals.", "XY 控件需要两个信号。"));
        return;
    }
    let (x_index, y_index) = (selected[0], selected[1]);
    let [x_min, x_max] = metric_bounds(&signals[x_index], samples, x_index);
    let [y_min, y_max] = metric_bounds(&signals[y_index], samples, y_index);
    let (response, painter) = ui.allocate_painter(
        egui::vec2(ui.available_width().max(180.), 190.),
        egui::Sense::hover(),
    );
    let plot = response.rect.shrink2(egui::vec2(36., 18.));
    painter.rect_filled(plot, 2., ui.visuals().extreme_bg_color);
    let points: Vec<_> = samples
        .iter()
        .filter_map(|sample| {
            let x = sample.values.get(x_index).copied().flatten()?;
            let y = sample.values.get(y_index).copied().flatten()?;
            Some(egui::pos2(
                plot.left() + ((x - x_min) / (x_max - x_min)).clamp(0., 1.) as f32 * plot.width(),
                plot.bottom()
                    - ((y - y_min) / (y_max - y_min)).clamp(0., 1.) as f32 * plot.height(),
            ))
        })
        .collect();
    if points.len() > 1 {
        painter.add(egui::Shape::line(
            points,
            egui::Stroke::new(1.5_f32, ui.visuals().hyperlink_color),
        ));
    }
    painter.text(
        plot.left_bottom() + egui::vec2(0., 4.),
        egui::Align2::LEFT_TOP,
        &signals[x_index].label,
        egui::FontId::proportional(9.),
        ui.visuals().weak_text_color(),
    );
    painter.text(
        plot.left_top() + egui::vec2(-4., 0.),
        egui::Align2::RIGHT_TOP,
        &signals[y_index].label,
        egui::FontId::proportional(9.),
        ui.visuals().weak_text_color(),
    );
}

fn draw_digital(
    painter: &egui::Painter,
    entries: impl Iterator<Item = Option<egui::Pos2>>,
    stroke: egui::Stroke,
) {
    let mut points = Vec::<egui::Pos2>::new();
    for point in entries.chain(std::iter::once(None)) {
        if let Some(point) = point {
            if let Some(last) = points.last() {
                points.push(egui::pos2(point.x, last.y));
            }
            points.push(point);
        } else if points.len() > 1 {
            painter.add(egui::Shape::line(std::mem::take(&mut points), stroke));
        } else {
            points.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::pages::live_view_setup::oscilloscope::ScopeView;

    #[test]
    fn eight_channel_scope_renders_full_buffer_with_cursors() {
        let signals = (0..8)
            .map(|index| ViewSignal {
                id: format!("ch{index}"),
                label: format!("Channel {index}"),
                unit: "V".into(),
                color: [125, 162, 224],
                range: None,
            })
            .collect::<Vec<_>>();
        let widget = ViewWidget {
            kind: ViewWidgetKind::Waveform,
            title: None,
            signals: signals.iter().map(|s| s.id.clone()).collect(),
            window_ms: None,
            span: 1,
        };
        let samples = (0..8192)
            .map(|index| ViewSample {
                time_ms: f64::from(index),
                values: (0..8)
                    .map(|channel| {
                        Some(
                            (f64::from(index) * 0.004 + f64::from(channel)).sin()
                                * f64::from(channel + 1),
                        )
                    })
                    .collect(),
            })
            .collect::<Vec<_>>();
        let samples = samples.iter().collect::<Vec<_>>();
        let ctx = egui::Context::default();
        let mut elapsed = Vec::new();
        for frame in 0..31 {
            let start = Instant::now();
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(970., 500.),
                    )),
                    events: vec![egui::Event::PointerMoved(egui::pos2(360., 120.))],
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.ctx().data_mut(|data| {
                            data.insert_temp(
                                ui.next_auto_id().with("scope"),
                                ScopeView {
                                    measuring: true,
                                    normalize: true,
                                    cursors: [Some(500.), Some(1000.)],
                                    ..Default::default()
                                },
                            )
                        });
                        time_chart_widget(
                            ui,
                            &widget,
                            &signals,
                            &samples,
                            0.,
                            8191.,
                            false,
                            Language::English,
                        );
                    });
                },
            );
            if frame != 0 {
                elapsed.push(start.elapsed());
            }
        }
        elapsed.sort_unstable();
        eprintln!(
            "Scope 8 × 8192 · median {:?} · p95 {:?}",
            elapsed[15], elapsed[28]
        );
        if std::env::var_os("PROBEX_PERF_STRICT").is_some() {
            assert!(
                elapsed[28] < Duration::from_millis(6),
                "Scope 8 × 8192 p95 {:?} exceeded 6 ms budget",
                elapsed[28]
            );
        }
    }
}
