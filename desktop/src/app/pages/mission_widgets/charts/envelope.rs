// SPDX-License-Identifier: BSD-3-Clause

use super::*;
use std::ops::Range;

pub(super) fn bucket_ranges(
    samples: &[&ViewSample],
    start: f64,
    span: f64,
    width: f32,
) -> Vec<Range<usize>> {
    // Build screen-space buckets once for all channels. At most two extrema
    // per bucket are drawn, regardless of the number of samples in the window.
    let scale = f64::from(width.min(520.)) / span;
    let mut buckets = Vec::new();
    let mut column = None;
    let mut first = 0;
    for (index, sample) in samples.iter().enumerate() {
        let next = ((sample.time_ms - start) * scale) as i32;
        if let Some(previous) = column.replace(next) {
            if previous != next {
                buckets.push(first..index);
                first = index;
            }
        }
    }
    if first < samples.len() {
        buckets.push(first..samples.len());
    }
    buckets
}

pub(super) fn draw_envelope(
    painter: &egui::Painter,
    samples: &[&ViewSample],
    buckets: &[Range<usize>],
    channel: usize,
    point: impl Fn(f64, f64) -> egui::Pos2,
    stroke: egui::Stroke,
) {
    let mut points = Vec::with_capacity(buckets.len() * 2);
    for bucket in buckets {
        let mut low = f64::INFINITY;
        let mut high = f64::NEG_INFINITY;
        let mut at_low = 0.;
        let mut at_high = 0.;
        for sample in &samples[bucket.clone()] {
            if let Some(value) = sample
                .values
                .get(channel)
                .copied()
                .flatten()
                .filter(|v| v.is_finite())
            {
                if value < low {
                    low = value;
                    at_low = sample.time_ms;
                }
                if value > high {
                    high = value;
                    at_high = sample.time_ms;
                }
            }
        }
        if low.is_infinite() {
            if points.len() > 1 {
                painter.add(egui::Shape::line(std::mem::take(&mut points), stroke));
            } else {
                points.clear();
            }
        } else if low == high {
            points.push(point(at_low, low));
        } else if at_low <= at_high {
            points.extend([point(at_low, low), point(at_high, high)]);
        } else {
            points.extend([point(at_high, high), point(at_low, low)]);
        }
    }
    if points.len() > 1 {
        painter.add(egui::Shape::line(points, stroke));
    } else if let Some(point) = points.pop() {
        painter.circle_filled(point, 1.5, stroke.color);
    }
}
