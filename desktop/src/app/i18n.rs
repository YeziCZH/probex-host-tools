// SPDX-License-Identifier: BSD-3-Clause

use super::*;
use crate::task_manager::TaskState;

pub(crate) fn copied(l: Language) -> &'static str {
    crate::shared::prefs::copied(l)
}

pub(crate) fn task_state(l: Language, state: TaskState) -> &'static str {
    crate::shared::prefs::task_state_label(l, state)
}

impl App {
    pub(crate) fn status_feedback(&mut self, ctx: &egui::Context) {
        let l = self.prefs.language;
        if let Some(error) = &self.error {
            let mut dismiss = false;
            egui::TopBottomPanel::top("desktop-error").show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    dismiss = ui
                        .small_button("×")
                        .on_hover_text(l.t("Dismiss error", "关闭错误提示"))
                        .clicked();
                    ui.colored_label(ui.visuals().error_fg_color, error);
                });
            });
            if dismiss {
                self.error = None;
            }
        }
        if !self.note.is_empty() {
            self.toast = Some((std::mem::take(&mut self.note), Instant::now()));
        }
        let ttl = Duration::from_millis(3500);
        let Some((message, started)) = &self.toast else {
            return;
        };
        let remaining = ttl.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(remaining.min(Duration::from_millis(70)));
        let mut dismiss = false;
        egui::Area::new(egui::Id::new("desktop-toast"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16., -18.))
            .show(ctx, |ui| {
                ui.set_opacity((remaining.as_secs_f32() / 0.35).min(1.));
                egui::Frame::popup(ui.style())
                    .corner_radius(kit::RADIUS_MD)
                    .show(ui, |ui| {
                        ui.set_max_width(380.);
                        ui.horizontal_wrapped(|ui| {
                            dismiss = ui
                                .small_button("×")
                                .on_hover_text(l.t("Dismiss notice", "关闭提示"))
                                .clicked();
                            ui.label(message);
                        });
                    });
            });
        if dismiss {
            self.toast = None;
        }
    }
}
