// SPDX-License-Identifier: BSD-3-Clause

use super::*;

impl State {
    pub(super) fn export_log_button(&mut self, ui: &mut egui::Ui, label: &str) {
        if ui
            .add_enabled(
                self.aux.is_none() && !self.log.is_empty(),
                egui::Button::new(label),
            )
            .clicked()
        {
            if let Some(path) = rfd::FileDialog::new().set_file_name("rtt.log").save_file() {
                let data = self.log.raw_bytes();
                self.run_aux(
                    move || std::fs::write(path, data),
                    |state, result| {
                        if let Err(error) = result {
                            state.status = error.to_string();
                        }
                    },
                );
            }
        }
    }

    pub(super) fn send_terminal_keys(&self, ui: &egui::Ui) {
        let output = super::terminal::encode_terminal_keys(
            ui,
            super::terminal::TerminalKeyOptions::default(),
        );
        if !output.is_empty() {
            self.send(Command::Write(output));
        }
    }

    pub(super) fn console(&mut self, ui: &mut egui::Ui, chinese: bool, height: Option<f32>) {
        let t = |en: &'static str, zh: &'static str| if chinese { zh } else { en };
        kit::card(ui, t("Console", "控制台"), |ui| {
            if let Some(block) = &self.block {
                let former = (self.up, self.down);
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("Up", "上行"));
                    egui::ComboBox::from_id_salt("rt-up")
                        .width(112.)
                        .selected_text(self.up.to_string())
                        .show_ui(ui, |ui| {
                            for channel in &block.up {
                                let name = channel.name.as_deref().unwrap_or("");
                                ui.selectable_value(
                                    &mut self.up,
                                    channel.index as u8,
                                    format!("{} · {name}", channel.index),
                                );
                            }
                        });
                    ui.label(t("Down", "下行"));
                    egui::ComboBox::from_id_salt("rt-down")
                        .width(112.)
                        .selected_text(self.down.map_or("—".into(), |v| v.to_string()))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.down, None, t("Read only", "仅接收"));
                            for channel in &block.down {
                                let name = channel.name.as_deref().unwrap_or("");
                                ui.selectable_value(
                                    &mut self.down,
                                    Some(channel.index as u8),
                                    format!("{} · {name}", channel.index),
                                );
                            }
                        });
                });
                if former != (self.up, self.down) {
                    self.send(Command::Channels(self.up, self.down));
                }
            }
            ui.horizontal_wrapped(|ui| {
                kit::segmented(
                    ui,
                    &mut self.terminal,
                    &[(false, t("Log", "日志")), (true, t("Terminal", "终端"))],
                );
                let active = self.active();
                self.recorder.show(
                    ui,
                    if chinese {
                        crate::app::Language::Chinese
                    } else {
                        crate::app::Language::English
                    },
                    active,
                );
                ui.checkbox(&mut self.auto_scroll, t("Auto-scroll", "自动滚动"));
                ui.checkbox(&mut self.timestamps, t("Time", "时间戳"));
                ui.checkbox(&mut self.hex, t("Hex", "十六进制"));
                ui.add_enabled(
                    !self.hex,
                    kit::input(&mut self.filter, 102.).hint_text(t("Filter", "筛选")),
                );
                if ui
                    .add_enabled(!self.log.is_empty(), egui::Button::new(t("Clear", "清空")))
                    .clicked()
                {
                    self.log.clear();
                }
                self.export_log_button(ui, t("Export…", "导出…"));
            });
            let height = height
                .unwrap_or_else(|| (ui.ctx().available_rect().height() - 360.).clamp(175., 420.));
            let active = self.active();
            let rect = render_log(
                ui,
                &self.log,
                &mut self.filtered,
                &self.filter,
                LogDisplay {
                    id: "rtt-stream",
                    language: if chinese {
                        crate::app::Language::Chinese
                    } else {
                        crate::app::Language::English
                    },
                    height,
                    timestamps: self.timestamps,
                    hex: self.hex,
                    auto_scroll: self.auto_scroll,
                    empty: if active {
                        t("Waiting for target output…", "等待目标输出…")
                    } else {
                        t(
                            "Connect RTT to view target output.",
                            "连接 RTT 后查看目标输出。",
                        )
                    },
                },
            );

            let external_input =
                self.endpoint_pending || !self.pty.is_empty() || !self.bridge.is_empty();
            if external_input {
                ui.label(t(
                    "Input is owned by the external Bridge or PTY.",
                    "当前输入由外部桥接或 PTY 接管。",
                ));
            } else if self.terminal && active && self.down.is_some() {
                let response =
                    ui.interact(rect, egui::Id::new("rtt-console"), egui::Sense::click());
                if response.clicked() {
                    response.request_focus();
                }
                if response.has_focus() {
                    self.send_terminal_keys(ui);
                } else {
                    ui.label(t(
                        "Click the terminal to send keystrokes.",
                        "点击终端以发送按键。",
                    ));
                }
            } else if !self.terminal {
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 110.).max(110.);
                    let enabled = active && self.down.is_some();
                    let input = ui.add_enabled(
                        enabled,
                        kit::input(&mut self.input, width - 60.)
                            .hint_text(t("Text to send", "输入要发送的文本")),
                    );
                    line_ending(ui, "rtt-line-ending", &mut self.line_ending);
                    let enter =
                        input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                    if kit::primary_enabled(ui, enabled, t("Send", "发送")).clicked()
                        || (enabled && enter)
                    {
                        let mut bytes = std::mem::take(&mut self.input).into_bytes();
                        bytes.extend_from_slice(self.line_ending.bytes());
                        self.send(Command::Write(bytes));
                        input.request_focus();
                    }
                });
            }
        });
    }

    pub(super) fn endpoints(&mut self, ui: &mut egui::Ui, chinese: bool) {
        let t = |en: &'static str, zh: &'static str| if chinese { zh } else { en };
        kit::card(ui, t("TCP / Telnet bridge", "TCP / Telnet 桥接"), |ui| {
            ui.add_enabled_ui(self.bridge.is_empty(), |ui| {
                kit::caption(ui, t("Protocol", "协议"));
                egui::ComboBox::from_id_salt("rt-protocol")
                    .width(ui.available_width())
                    .selected_text(if self.telnet { "Telnet" } else { "Raw TCP" })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.telnet, false, "Raw TCP");
                        ui.selectable_value(&mut self.telnet, true, "Telnet");
                    });
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        kit::caption(ui, t("Address", "监听地址"));
                        kit::readout(ui, 96., "127.0.0.1");
                    });
                    ui.vertical(|ui| {
                        kit::caption(ui, t("Port", "端口"));
                        ui.add(egui::DragValue::new(&mut self.port));
                    });
                });
            });
            if self.bridge.is_empty() {
                if kit::primary_enabled(
                    ui,
                    !self.endpoint_pending && self.block.is_some(),
                    t("Start bridge", "启动桥接"),
                )
                .clicked()
                {
                    self.endpoint_pending = true;
                    self.send(Command::Bridge(self.port, self.telnet));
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
                        "rtt-bridge",
                        t("Copy", "复制"),
                        t("Copied ✓", "已复制 ✓"),
                        &command,
                    );
                    if ui.button(t("Stop bridge", "停止桥接")).clicked() {
                        self.send(Command::StopBridge);
                    }
                });
            }
        });
        #[cfg(unix)]
        kit::card(ui, t("Local PTY", "本地 PTY"), |ui| {
            ui.label(
                egui::RichText::new(t(
                    "Expose the RTT stream to a local termios application.",
                    "将 RTT 数据流连接到本机 termios 程序。",
                ))
                .weak(),
            );
            if self.pty.is_empty() {
                if ui
                    .add_enabled(
                        self.block.is_some() && !self.endpoint_pending,
                        egui::Button::new(t("Open PTY", "打开 PTY")),
                    )
                    .clicked()
                {
                    self.endpoint_pending = true;
                    self.send(Command::OpenPty);
                }
            } else {
                kit::code(ui, &self.pty);
                ui.horizontal_wrapped(|ui| {
                    kit::copy_button(
                        ui,
                        "rtt-pty",
                        t("Copy path", "复制路径"),
                        t("Copied ✓", "已复制 ✓"),
                        &self.pty,
                    );
                    if ui.button(t("Close PTY", "关闭 PTY")).clicked() {
                        self.send(Command::ClosePty);
                    }
                });
            }
        });
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LineEnding {
    #[default]
    None,
    Lf,
    CrLf,
}

impl LineEnding {
    pub(crate) fn bytes(self) -> &'static [u8] {
        match self {
            Self::None => b"",
            Self::Lf => b"\n",
            Self::CrLf => b"\r\n",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::None => "—",
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
        }
    }
}

pub(crate) fn line_ending(ui: &mut egui::Ui, id: &str, ending: &mut LineEnding) {
    egui::ComboBox::from_id_salt(id)
        .width(54.)
        .selected_text(ending.label())
        .show_ui(ui, |ui| {
            for choice in [LineEnding::None, LineEnding::Lf, LineEnding::CrLf] {
                ui.selectable_value(ending, choice, choice.label());
            }
        });
}

pub(crate) use super::terminal::{render_log, LineFilter, LogDisplay};

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn full_rtt_buffer_renders_visible_rows() {
        let pattern = (30..=37)
            .chain(90..=97)
            .map(|color| format!("中文\x1b[{color}mboot ready\x1b[0m 01234567890123456789\n"))
            .collect::<String>();
        let mut buffer = RttBuffer::default();
        let bytes = pattern.repeat((256 * 1024) / pattern.len() + 1);
        for bytes in bytes.as_bytes().chunks(257) {
            buffer.push_bytes(bytes);
        }
        assert_eq!(buffer.raw_bytes().len(), 256 * 1024);
        let mut filter = LineFilter::default();
        let ctx = egui::Context::default();
        let mut times = Vec::new();
        for frame in 0..61 {
            let started = Instant::now();
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(760., 500.),
                    )),
                    ..Default::default()
                },
                |context| {
                    egui::CentralPanel::default().show(context, |ui| {
                        let viewport = render_log(
                            ui,
                            &buffer,
                            &mut filter,
                            "",
                            LogDisplay {
                                id: "stress-console",
                                language: crate::app::Language::English,
                                height: 420.,
                                timestamps: true,
                                hex: false,
                                auto_scroll: true,
                                empty: "",
                            },
                        );
                        assert!(viewport.is_positive());
                    });
                },
            );
            if frame != 0 {
                times.push(started.elapsed());
            }
        }
        times.sort_unstable();
        println!(
            "RTT full 256 KiB buffer, egui CPU frame median {:?}, p95 {:?}",
            times[times.len() / 2],
            times[56]
        );
        if std::env::var_os("PROBEX_PERF_STRICT").is_some() {
            assert!(
                times[56] < std::time::Duration::from_millis(4),
                "RTT 256 KiB buffer p95 {:?} exceeded 4 ms budget",
                times[56]
            );
        }
    }
}
