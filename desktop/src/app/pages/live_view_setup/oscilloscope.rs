// SPDX-License-Identifier: BSD-3-Clause

use super::*;

#[derive(Clone, Default)]
pub(crate) struct ScopeView {
    pub(crate) range: Option<[f64; 2]>,
    pub(crate) hidden: BTreeSet<String>,
    pub(crate) normalize: bool,
    pub(crate) measuring: bool,
    pub(crate) cursors: [Option<f64>; 2],
}

impl ScopeView {
    pub(crate) fn interact(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        plot: egui::Rect,
        bounds: [f64; 2],
        shown: [f64; 2],
    ) -> Option<(egui::Pos2, f64)> {
        let span = shown[1] - shown[0];
        let pointer = response.hover_pos().filter(|pos| plot.contains(*pos));
        let marker = pointer.map(|pos| {
            (
                pos,
                shown[0] + span * f64::from((pos.x - plot.left()) / plot.width()),
            )
        });
        if response.double_clicked() {
            self.range = None;
        }
        if let Some((pos, time)) = marker {
            if self.measuring {
                if response.clicked_by(egui::PointerButton::Primary) {
                    self.cursors[0] = Some(time);
                }
                if response.clicked_by(egui::PointerButton::Secondary) {
                    self.cursors[1] = Some(time);
                }
            }
            let wheel = ui.input_mut(|input| std::mem::take(&mut input.smooth_scroll_delta.y));
            if wheel != 0. {
                let fraction = f64::from((pos.x - plot.left()) / plot.width());
                let max = (bounds[1] - bounds[0]).max(0.2);
                let width = (span * (-f64::from(wheel) / 300.).exp()).clamp(0.2, max);
                self.range = Some(clamped_range(time - fraction * width, width, bounds));
            }
        }
        if !self.measuring && response.dragged_by(egui::PointerButton::Primary) {
            let delta = span * f64::from(response.drag_delta().x / plot.width());
            self.range = Some(clamped_range(shown[0] - delta, span, bounds));
        }
        marker
    }
}

fn clamped_range(start: f64, span: f64, bounds: [f64; 2]) -> [f64; 2] {
    let start = start.clamp(bounds[0], (bounds[1] - span).max(bounds[0]));
    [start, start + span]
}

pub(crate) fn channel_value(samples: &[&ViewSample], time: f64, channel: usize) -> Option<f64> {
    let last = samples.last()?;
    if time < samples.first()?.time_ms || time > last.time_ms {
        return None;
    }
    let index = samples.partition_point(|sample| sample.time_ms < time);
    let next = *samples.get(index)?;
    let y = next.values.get(channel).copied().flatten()?;
    if index == 0 || next.time_ms == time {
        return Some(y);
    }
    let previous = samples[index - 1];
    let before = previous.values.get(channel).copied().flatten()?;
    let fraction = (time - previous.time_ms) / (next.time_ms - previous.time_ms);
    Some(before + fraction * (y - before))
}

pub(crate) fn measurement(a: f64, b: f64, y_a: f64, y_b: f64) -> (f64, Option<f64>, f64) {
    let dt = b - a;
    (
        dt,
        (dt.abs() > f64::EPSILON).then(|| 1000. / dt.abs()),
        y_b - y_a,
    )
}

pub(crate) fn normalized(value: f64, [min, max]: [f64; 2]) -> f64 {
    if max > min {
        (100. * (value - min) / (max - min)).clamp(0., 100.)
    } else {
        50.
    }
}

#[derive(Default)]
pub(super) struct Trigger {
    pub(super) channel: usize,
    pub(super) falling: bool,
    pub(super) level: f64,
    pub(super) frozen: bool,
    previous: Option<f64>,
    capture: Option<(usize, Option<usize>)>,
}

impl Trigger {
    pub(super) fn arm(&mut self, count: usize) {
        self.capture = Some((count.max(2), None));
        self.previous = None;
        self.frozen = false;
    }

    pub(super) fn reset(&mut self) {
        self.capture = None;
        self.previous = None;
        self.frozen = false;
    }

    pub(super) fn armed(&self) -> bool {
        self.capture.is_some()
    }

    pub(super) fn push(&mut self, history: &mut VecDeque<ViewSample>, sample: ViewSample) -> bool {
        if self.frozen {
            return false;
        }
        let new = sample.values.get(self.channel).copied().flatten();
        let previous = std::mem::replace(&mut self.previous, new);
        let available = history.len();
        history.push_back(sample);
        if let Some((count, remaining)) = &mut self.capture {
            if let Some(remaining) = remaining {
                *remaining -= 1;
                if *remaining == 0 {
                    self.frozen = true;
                    self.capture = None;
                    return true;
                }
            } else {
                let pre = *count * 3 / 10;
                let crossed = previous.zip(new).is_some_and(|(old, current)| {
                    if self.falling {
                        old > self.level && current <= self.level
                    } else {
                        old < self.level && current >= self.level
                    }
                });
                if available >= pre && crossed {
                    history.drain(..available - pre);
                    *remaining = Some(*count - pre - 1);
                }
            }
        }
        if history.len() > SAMPLE_LIMIT {
            history.pop_front();
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dual_cursor_computes_delta_time_frequency_and_delta_y() {
        assert_eq!(measurement(2., 12., 2., 7.), (10., Some(100.), 5.));
        assert_eq!(measurement(5., 5., 2., 2.), (0., None, 0.));
    }

    #[test]
    fn edge_trigger_captures_pre_and_post_window() {
        for falling in [false, true] {
            let mut trigger = Trigger {
                level: 0.5,
                falling,
                ..Default::default()
            };
            trigger.arm(10);
            let mut history = VecDeque::new();
            let mut finished = None;
            for index in 0..20 {
                let high = (index >= 8) != falling;
                if trigger.push(
                    &mut history,
                    ViewSample {
                        time_ms: f64::from(index),
                        values: vec![Some(f64::from(high))],
                    },
                ) {
                    finished = Some(index);
                }
            }
            assert_eq!(finished, Some(14));
            assert_eq!(history.len(), 10);
            assert_eq!(history[0].time_ms, 5.);
            assert_eq!(history[3].time_ms, 8.);
        }
    }

    #[test]
    fn normalized_plot_maps_disparate_ranges_without_collapse() {
        assert_eq!(normalized(1.65, [0., 3.3]), 50.);
        assert_eq!(normalized(6000., [0., 12000.]), 50.);
        assert_eq!(normalized(1., [1., 1.]), 50.);
    }
}
