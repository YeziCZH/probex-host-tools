// SPDX-License-Identifier: BSD-3-Clause

use super::*;
use crate::app::Language;

impl State {
    pub(super) fn compact_toolbar(&mut self, ui: &mut egui::Ui, chinese: bool) {
        let l = if chinese {
            Language::Chinese
        } else {
            Language::English
        };
        if self.active() && !self.status.is_empty() {
            ui.weak(&self.status);
        }
        ui.add(kit::input(&mut self.filter, 100.).hint_text(l.t("Search", "搜索")));
        if ui
            .add_enabled(
                !self.log.is_empty(),
                egui::Button::new(l.t("Clear", "清空")),
            )
            .clicked()
        {
            self.log.clear();
        }
        self.export_log_button(ui, l.t("Export…", "导出…"));
        self.recorder.show(ui, l, self.active());
        let can_send = self.can_send();
        let input = ui.add_enabled(
            can_send,
            kit::input(&mut self.input, 105.).hint_text(l.t("Send text", "发送文本")),
        );
        let enter = input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        if ui
            .add_enabled(can_send, egui::Button::new(l.t("Send", "发送")))
            .clicked()
            || (can_send && enter)
        {
            let mut bytes = std::mem::take(&mut self.input).into_bytes();
            bytes.extend_from_slice(self.line_ending.bytes());
            self.send_macro(bytes);
            input.request_focus();
        }
    }

    pub(super) fn compact_log(&mut self, ui: &mut egui::Ui, chinese: bool, height: f32) {
        let l = if chinese {
            Language::Chinese
        } else {
            Language::English
        };
        let rect = console::render_log(
            ui,
            &self.log,
            &mut self.filtered,
            &self.filter,
            console::LogDisplay {
                id: "rtt-docked",
                language: l,
                height,
                timestamps: self.timestamps,
                hex: self.hex,
                auto_scroll: self.auto_scroll,
                empty: l.t(
                    "Connect RTT to view target output.",
                    "连接 RTT 后查看目标输出。",
                ),
            },
        );
        if self.terminal && self.can_send() {
            let terminal = ui.interact(rect, egui::Id::new("rtt-console"), egui::Sense::click());
            if terminal.clicked() {
                terminal.request_focus();
            }
            if terminal.has_focus() {
                self.send_terminal_keys(ui);
            }
        }
    }
}
