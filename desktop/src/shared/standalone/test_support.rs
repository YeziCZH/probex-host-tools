// SPDX-License-Identifier: BSD-3-Clause

use eframe::egui;

use super::*;
use crate::shared::prefs::{add_cjk_font, Theme};

pub fn test_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    let _ = add_cjk_font(&ctx);
    ctx
}

pub fn render_settled<T: StandaloneTool>(
    shell: &mut StandaloneShell<T>,
    ctx: &egui::Context,
    size: [f32; 2],
) -> Vec<egui::epaint::ClippedShape> {
    let mut shapes = Vec::new();
    for step in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size.into())),
            time: Some(f64::from(step + 1)),
            ..Default::default()
        };
        shapes = ctx.run(input, |ctx| shell.update_frame(ctx)).shapes;
    }
    shapes
}

pub fn collect_overflows(shapes: &[egui::epaint::ClippedShape], screen_right: f32) -> Vec<String> {
    let mut violations = Vec::new();
    for clipped in shapes {
        let bounds = clipped.shape.visual_bounding_rect();
        if !bounds.is_positive() {
            continue;
        }
        let clipped_by_inner = clipped.clip_rect.right() < screen_right - 12.;
        let effective_right = if clipped_by_inner {
            bounds.right().min(clipped.clip_rect.right())
        } else {
            bounds.right()
        };
        if effective_right > screen_right + 1.5 {
            violations.push(format!(
                "rect={:?} right={:.1} > screen={:.1} (clip_right={:.1})",
                bounds,
                bounds.right(),
                screen_right,
                clipped.clip_rect.right()
            ));
        }
    }
    violations
}

pub fn assert_columns_bottom_aligned(
    shapes: &[egui::epaint::ClippedShape],
    right_col_left: f32,
    label: &str,
) {
    let cards: Vec<_> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if r.stroke.width > 0.
                    && r.rect.left() >= 10.
                    && r.rect.top() >= 60.
                    && r.rect.width() > 220.
                    && r.rect.width() < right_col_left * 1.4 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    let left_bottom = cards
        .iter()
        .filter(|r| r.left() < right_col_left - 2.)
        .map(|r| r.bottom())
        .fold(f32::NEG_INFINITY, f32::max);
    let right_bottom = cards
        .iter()
        .filter(|r| r.left() >= right_col_left - 2.)
        .map(|r| r.bottom())
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        (left_bottom - right_bottom).abs() <= 0.5,
        "{label}: column bottoms misaligned left={left_bottom:.1}, right={right_bottom:.1}"
    );
}

pub fn cycle_themes() -> [Theme; 5] {
    [
        Theme::Warm,
        Theme::Graphite,
        Theme::Navy,
        Theme::Forest,
        Theme::Contrast,
    ]
}
