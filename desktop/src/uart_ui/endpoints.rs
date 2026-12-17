// SPDX-License-Identifier: BSD-3-Clause

use super::*;

impl State {
    pub(super) fn serial_framing_menu(&mut self, ui: &mut egui::Ui, l: Language) {
        let summary = self.config.framing_short();
        ui.menu_button(&summary, |ui| {
            kit::caption(ui, l.t("Data bits", "数据位"));
            ui.horizontal(|ui| {
                for (bits, label) in [
                    (DataBits::Five, "5"),
                    (DataBits::Six, "6"),
                    (DataBits::Seven, "7"),
                    (DataBits::Eight, "8"),
                ] {
                    ui.selectable_value(&mut self.config.data_bits, bits, label);
                }
            });
            kit::caption(ui, l.t("Parity", "校验位"));
            ui.horizontal(|ui| {
                for (parity, label) in [
                    (Parity::None, l.t("None", "无")),
                    (Parity::Odd, l.t("Odd", "奇")),
                    (Parity::Even, l.t("Even", "偶")),
                ] {
                    ui.selectable_value(&mut self.config.parity, parity, label);
                }
            });
            kit::caption(ui, l.t("Stop bits", "停止位"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.config.stop_bits, StopBits::One, "1");
                ui.selectable_value(&mut self.config.stop_bits, StopBits::Two, "2");
            });
            kit::caption(ui, l.t("Flow control", "流控"));
            for (flow, label) in [
                (FlowControl::None, l.t("None", "无流控")),
                (FlowControl::Software, "XON/XOFF"),
                (FlowControl::Hardware, "RTS/CTS"),
            ] {
                ui.selectable_value(&mut self.config.flow_control, flow, label);
            }
        })
        .response
        .on_hover_text(l.t(
            "Configure serial termios line framing (data bits, parity, stop bits and flow control).",
            "配置串口 termios 帧格式（数据位、校验位、停止位与流控）。",
        ));
    }

    pub(super) fn endpoints_panel(&mut self, ui: &mut egui::Ui, l: Language) {
        kit::card(ui, l.t("TCP / Telnet bridge", "TCP / Telnet 桥接"), |ui| {
            ui.add_enabled_ui(self.bridge.is_empty(), |ui| {
                kit::caption(ui, l.t("Protocol", "协议"));
                ComboBox::from_id_salt("uart-protocol")
                    .width(ui.available_width())
                    .selected_text(if self.telnet { "Telnet" } else { "Raw TCP" })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.telnet, false, "Raw TCP");
                        ui.selectable_value(&mut self.telnet, true, "Telnet");
                    });
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        kit::caption(ui, l.t("Address", "监听地址"));
                        kit::readout(ui, 96., "127.0.0.1");
                    });
                    ui.vertical(|ui| {
                        kit::caption(ui, l.t("Port", "端口"));
                        ui.add(egui::DragValue::new(&mut self.tcp_port));
                    });
                });
            });
            if self.bridge.is_empty() {
                if kit::primary_enabled(
                    ui,
                    !self.endpoint_pending && self.connected,
                    l.t("Start bridge", "启动桥接"),
                )
                .clicked()
                {
                    self.endpoint_pending = true;
                    self.command(Command::Bridge(self.tcp_port, self.telnet));
                }
            } else {
                let command = if self.telnet {
                    self.bridge
                        .rsplit_once(':')
                        .map(|(address, port)| format!("telnet {address} {port}"))
                        .unwrap_or_else(|| self.bridge.clone())
                } else {
                    self.bridge.clone()
                };
                kit::code(ui, &command);
                ui.horizontal_wrapped(|ui| {
                    kit::copy_button(
                        ui,
                        "uart-bridge",
                        l.t("Copy", "复制"),
                        crate::app::i18n::copied(l),
                        &command,
                    );
                    if ui.button(l.t("Stop bridge", "停止桥接")).clicked() {
                        self.command(Command::StopBridge);
                    }
                });
            }
        });
        #[cfg(unix)]
        kit::card(ui, l.t("Local PTY", "本地 PTY"), |ui| {
            ui.label(
                egui::RichText::new(l.t(
                    "Expose the CDC-UART stream to a local termios application (minicom, picocom, screen).",
                    "将 CDC-UART 数据流暴露给本机 termios 终端程序（如 minicom、picocom、screen）。",
                ))
                .weak(),
            );
            if self.pty.is_empty() {
                if ui
                    .add_enabled(
                        self.connected && !self.endpoint_pending,
                        egui::Button::new(l.t("Open PTY", "打开 PTY")),
                    )
                    .clicked()
                {
                    self.endpoint_pending = true;
                    self.command(Command::OpenPty);
                }
            } else {
                kit::code(ui, &self.pty);
                ui.horizontal_wrapped(|ui| {
                    kit::copy_button(
                        ui,
                        "uart-pty",
                        l.t("Copy path", "复制路径"),
                        crate::app::i18n::copied(l),
                        &self.pty,
                    );
                    if ui.button(l.t("Close PTY", "关闭 PTY")).clicked() {
                        self.command(Command::ClosePty);
                    }
                });
            }
        });
    }
}
