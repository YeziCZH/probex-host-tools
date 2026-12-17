// SPDX-License-Identifier: BSD-3-Clause

mod endpoints;

use std::{
    sync::{atomic::Ordering, mpsc},
    thread,
    time::{Duration, Instant},
};

use eframe::egui::{self, ComboBox};
use probex_core::ProbeInfo;
use serialport::{DataBits, FlowControl, Parity, SerialPortInfo, StopBits};

use crate::{
    app::Language,
    rtt_ui::{
        buffer::RttBuffer,
        console::{line_ending, render_log, LineEnding, LineFilter, LogDisplay},
        terminal::{encode_terminal_keys, TerminalBackspace, TerminalEnter, TerminalKeyOptions},
    },
    uart::{self, Command, SerialConfig, Status, Worker},
    ui_kit as kit,
};

const BAUDS: [u32; 11] = [
    9_600, 19_200, 38_400, 57_600, 115_200, 230_400, 460_800, 921_600, 1_500_000, 2_000_000,
    3_000_000,
];
const BREAK_DURATION: Duration = Duration::from_millis(250);

type Inventory = Result<Vec<SerialPortInfo>, String>;

pub(crate) struct State {
    pub(crate) recorder: crate::rtt_ui::recorder::Recorder,
    worker: Option<Worker>,
    connected: bool,
    loading: Option<mpsc::Receiver<Inventory>>,
    export: Option<mpsc::Receiver<Result<(), String>>>,
    ports: Vec<SerialPortInfo>,
    port: String,
    probe: Option<String>,
    status: String,
    config: SerialConfig,
    next_refresh: Instant,
    rts: bool,
    dtr: bool,
    rts_supported: bool,
    dtr_supported: bool,
    log: RttBuffer,
    filter: LineFilter,
    query: String,
    terminal: bool,
    key_options: TerminalKeyOptions,
    auto_scroll: bool,
    hex: bool,
    timestamps: bool,
    text: String,
    ending: LineEnding,
    dropped: usize,
    telnet: bool,
    tcp_port: u16,
    bridge: String,
    pty: String,
    endpoint_pending: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            recorder: Default::default(),
            worker: None,
            connected: false,
            loading: None,
            export: None,
            ports: vec![],
            port: String::new(),
            probe: None,
            status: String::new(),
            config: SerialConfig::default(),
            next_refresh: Instant::now(),
            rts: false,
            dtr: false,
            rts_supported: false,
            dtr_supported: false,
            log: RttBuffer::default(),
            filter: LineFilter::default(),
            query: String::new(),
            terminal: false,
            key_options: TerminalKeyOptions::default(),
            auto_scroll: true,
            hex: false,
            timestamps: false,
            text: String::new(),
            ending: LineEnding::default(),
            dropped: 0,
            telnet: true,
            tcp_port: 19022,
            bridge: String::new(),
            pty: String::new(),
            endpoint_pending: false,
        }
    }
}

fn echo_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut echoed = Vec::with_capacity(bytes.len() + 4);
    for (index, &byte) in bytes.iter().enumerate() {
        if byte == b'\r' && bytes.get(index + 1) != Some(&b'\n') {
            echoed.extend_from_slice(b"\r\n");
        } else {
            echoed.push(byte);
        }
    }
    echoed
}

impl State {
    fn connect(&mut self, ctx: &egui::Context) {
        self.status.clear();
        self.rts = false;
        self.dtr = false;
        self.bridge.clear();
        self.pty.clear();
        self.endpoint_pending = false;
        self.worker = Some(uart::start(
            self.port.clone(),
            self.config,
            ctx.clone(),
            self.recorder.feed.clone(),
        ));
    }

    #[cfg(all(test, unix))]
    pub(crate) fn test_connect(&mut self, ctx: &egui::Context, path: String) {
        // serialport uses baud 0 to skip unsupported speed ioctls on macOS PTYs.
        if cfg!(target_os = "macos") {
            self.config.baud = 0;
        }
        self.port = path;
        self.connect(ctx);
    }

    #[cfg(test)]
    pub(crate) fn test_set_terminal(&mut self, enabled: bool) {
        self.terminal = enabled;
    }

    #[cfg(all(test, unix))]
    pub(crate) fn test_output(&self) -> Vec<u8> {
        self.log.raw_bytes()
    }

    fn external_input(&self) -> bool {
        self.endpoint_pending || !self.pty.is_empty() || !self.bridge.is_empty()
    }

    pub(crate) fn can_send(&self) -> bool {
        self.connected && !self.external_input()
    }

    pub(crate) fn send_macro(&mut self, bytes: Vec<u8>) {
        if self.can_send() {
            if self.terminal && self.key_options.local_echo {
                self.log.push_bytes(&echo_bytes(&bytes));
            }
            self.command(Command::Write(bytes));
        }
    }

    pub(crate) fn active(&self) -> bool {
        self.connected
    }

    pub(crate) fn connection_label(&self) -> Option<String> {
        self.connected.then(|| {
            format!(
                "{} · {} {}",
                self.port,
                self.config.baud,
                self.config.framing_short()
            )
        })
    }

    pub(crate) fn poll(&mut self) {
        if let Some(loading) = &self.loading {
            if let Ok(result) = loading.try_recv() {
                self.loading = None;
                match result {
                    Ok(ports) => self.ports = ports,
                    Err(error) => self.status = error,
                }
            }
        }
        if let Some(export) = &self.export {
            if let Ok(result) = export.try_recv() {
                self.export = None;
                if let Err(error) = result {
                    self.status = error;
                }
            }
        }
        let Some(worker) = &self.worker else { return };
        self.dropped += worker.dropped.swap(0, Ordering::Relaxed);
        for data in worker.data.try_iter().take(8) {
            self.log.push_bytes(&data);
        }
        let mut closed = false;
        for status in worker.status.try_iter() {
            match status {
                Status::Open {
                    rts_supported,
                    dtr_supported,
                } => {
                    self.connected = true;
                    self.rts_supported = rts_supported;
                    self.dtr_supported = dtr_supported;
                }
                Status::Bridge(address) => {
                    self.endpoint_pending = false;
                    self.bridge = address;
                }
                Status::Pty(path) => {
                    self.endpoint_pending = false;
                    self.pty = path;
                }
                Status::Closed => closed = true,
                Status::Error(error) => {
                    self.endpoint_pending = false;
                    self.status = error;
                }
            }
        }
        if closed {
            for data in worker.data.try_iter() {
                self.log.push_bytes(&data);
            }
            self.log.end_stream();
            self.connected = false;
            self.endpoint_pending = false;
            self.bridge.clear();
            self.pty.clear();
            self.worker = None;
        }
    }

    pub(crate) fn shutdown(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.finish();
        }
        self.recorder.finish();
    }

    pub(crate) fn stop(&self) {
        if let Some(worker) = &self.worker {
            worker.stop();
        }
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        if self.loading.is_some() {
            return;
        }
        self.next_refresh = Instant::now() + Duration::from_secs(2);
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        self.loading = Some(rx);
        thread::spawn(move || {
            let _ = tx.send(uart::inventory());
            repaint.request_repaint();
        });
    }

    fn command(&mut self, command: Command) {
        if let Some(worker) = &self.worker {
            if let Err(error) = worker.commands.try_send(command) {
                self.status = error.to_string();
            }
        }
    }

    fn send_terminal_keys(&mut self, ui: &egui::Ui) {
        let output = encode_terminal_keys(ui, self.key_options);
        if !output.is_empty() {
            if self.key_options.local_echo {
                self.log.push_bytes(&echo_bytes(&output));
            }
            self.command(Command::Write(output));
        }
    }

    fn connection_controls(&mut self, ui: &mut egui::Ui, probe: Option<&ProbeInfo>, l: Language) {
        let associated =
            |port: &SerialPortInfo| probe.is_some_and(|probe| uart::belongs_to(port, probe));
        let active = self.worker.is_some();
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(!active, |ui| {
                ComboBox::from_id_salt("uart-port")
                    .width(184.)
                    .selected_text(if self.port.is_empty() {
                        l.t("Choose a serial port", "选择串口")
                    } else {
                        &self.port
                    })
                    .show_ui(ui, |ui| {
                        for port in self
                            .ports
                            .iter()
                            .filter(|port| associated(port))
                            .chain(self.ports.iter().filter(|port| !associated(port)))
                        {
                            let label = if associated(port) {
                                format!(
                                    "{} · {}",
                                    port.port_name,
                                    l.t("this probe", "当前探针")
                                )
                            } else {
                                port.port_name.clone()
                            };
                            ui.selectable_value(&mut self.port, port.port_name.clone(), label);
                        }
                    });
                ComboBox::from_id_salt("uart-baud")
                    .width(96.)
                    .selected_text(self.config.baud.to_string())
                    .show_ui(ui, |ui| {
                        for baud in BAUDS {
                            ui.selectable_value(&mut self.config.baud, baud, baud.to_string());
                        }
                        ui.add(
                            egui::DragValue::new(&mut self.config.baud).range(300..=12_000_000),
                        );
                    });
                self.serial_framing_menu(ui, l);
            });
            if ui.button(l.t("Refresh ports", "刷新串口")).clicked() {
                self.refresh(ui.ctx());
            }
            if self.loading.is_some() {
                ui.spinner();
            }
            if active {
                if ui.button(l.t("Disconnect", "断开")).clicked() {
                    self.stop();
                }
            } else if kit::primary_enabled(ui, !self.port.is_empty(), l.t("Connect", "连接"))
                .clicked()
            {
                self.connect(ui.ctx());
            }
            let unavailable = l.t("The port could not set this signal", "串口无法设置该信号");
            let rts = ui.add_enabled(
                self.connected && self.rts_supported,
                egui::Checkbox::new(&mut self.rts, "RTS"),
            );
            let dtr = ui.add_enabled(
                self.connected && self.dtr_supported,
                egui::Checkbox::new(&mut self.dtr, "DTR"),
            );
            if self.connected && !self.rts_supported {
                rts.clone().on_disabled_hover_text(unavailable);
            }
            if self.connected && !self.dtr_supported {
                dtr.clone().on_disabled_hover_text(unavailable);
            }
            if rts.changed() {
                self.command(Command::Rts(self.rts));
            }
            if dtr.changed() {
                self.command(Command::Dtr(self.dtr));
            }
            if ui
                .add_enabled(self.connected, egui::Button::new(l.t("Break", "发送 Break")))
                .on_hover_text(l.t(
                    "Send a 250 ms serial break signal (tcsendbreak) for U-Boot, SysRq or bootloaders.",
                    "发送 250 ms 串口 Break 信号（tcsendbreak），用于 U-Boot、SysRq 或 Bootloader。",
                ))
                .clicked()
            {
                self.command(Command::Break(BREAK_DURATION));
            }
        });
        if !self.status.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.status);
        }
    }

    fn console_panel(&mut self, ui: &mut egui::Ui, l: Language, height: Option<f32>) {
        ui.horizontal_wrapped(|ui| {
            kit::segmented(
                ui,
                &mut self.terminal,
                &[(false, l.t("Log", "日志")), (true, l.t("Terminal", "终端"))],
            );
            self.recorder.show(ui, l, self.connected);
            ui.checkbox(&mut self.auto_scroll, l.t("Auto-scroll", "自动滚动"));
            ui.checkbox(&mut self.timestamps, l.t("Time", "时间戳"));
            ui.checkbox(&mut self.hex, l.t("Hex", "十六进制"));
            ui.add_enabled(
                !self.hex,
                kit::input(&mut self.query, 102.).hint_text(l.t("Filter", "筛选")),
            );
            if ui.button(l.t("Clear", "清空")).clicked() {
                self.log.clear();
                self.dropped = 0;
            }
            if ui
                .add_enabled(
                    self.export.is_none() && !self.log.is_empty(),
                    egui::Button::new(l.t("Export…", "导出…")),
                )
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new().set_file_name("uart.log").save_file() {
                    let bytes = self.log.raw_bytes();
                    let (tx, rx) = mpsc::channel();
                    let repaint = ui.ctx().clone();
                    self.export = Some(rx);
                    thread::spawn(move || {
                        let _ =
                            tx.send(std::fs::write(path, bytes).map_err(|error| error.to_string()));
                        repaint.request_repaint();
                    });
                }
            }
        });
        if self.terminal {
            ui.horizontal_wrapped(|ui| {
                ui.weak(l.t("Enter", "回车"));
                ComboBox::from_id_salt("uart-term-enter")
                    .width(64.)
                    .selected_text(self.key_options.enter.label())
                    .show_ui(ui, |ui| {
                        for choice in [TerminalEnter::Cr, TerminalEnter::Lf, TerminalEnter::CrLf] {
                            ui.selectable_value(
                                &mut self.key_options.enter,
                                choice,
                                choice.label(),
                            );
                        }
                    });
                ui.weak(l.t("Backspace", "退格"));
                ComboBox::from_id_salt("uart-term-bs")
                    .width(96.)
                    .selected_text(self.key_options.backspace.label())
                    .show_ui(ui, |ui| {
                        for choice in [TerminalBackspace::Del, TerminalBackspace::Bs] {
                            ui.selectable_value(
                                &mut self.key_options.backspace,
                                choice,
                                choice.label(),
                            );
                        }
                    });
                ui.checkbox(
                    &mut self.key_options.local_echo,
                    l.t("Local echo", "本地回显"),
                )
                .on_hover_text(l.t(
                    "Mirror typed keystrokes locally when the target does not echo input.",
                    "当目标板不回显输入时，在本地终端显示键入的字符。",
                ));
            });
        }
        if self.dropped != 0 {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!(
                    "{} · {}",
                    l.t("Bytes lost while rendering", "显示跟不上时丢失的字节数"),
                    self.dropped
                ),
            );
        }
        let rect = render_log(
            ui,
            &self.log,
            &mut self.filter,
            &self.query,
            LogDisplay {
                id: "uart-stream",
                language: l,
                height: height
                    .unwrap_or_else(|| (ui.ctx().screen_rect().height() - 320.).clamp(190., 540.)),
                auto_scroll: self.auto_scroll,
                hex: self.hex,
                timestamps: self.timestamps,
                empty: l.t("Waiting for serial data…", "等待串口数据…"),
            },
        );
        if self.external_input() {
            ui.label(l.t(
                "Input is owned by the external Bridge or PTY.",
                "当前输入由外部桥接或 PTY 接管。",
            ));
        } else if self.terminal && self.connected {
            let response = ui.interact(rect, egui::Id::new("uart-console"), egui::Sense::click());
            if response.clicked() {
                response.request_focus();
            }
            if response.has_focus() {
                ui.painter().rect_stroke(
                    rect,
                    3.,
                    egui::Stroke::new(1.5_f32, ui.visuals().hyperlink_color),
                    egui::StrokeKind::Inside,
                );
                self.send_terminal_keys(ui);
                ui.weak(l.t(
                    "Terminal active · Enter, Arrows, Esc and Ctrl+A–Z are sent directly.",
                    "终端已激活 · 回车、方向键、Esc 与 Ctrl+A–Z 将直接发送至串口。",
                ));
            } else {
                ui.label(l.t(
                    "Click the terminal to send keystrokes.",
                    "点击终端以发送按键。",
                ));
            }
        } else if !self.terminal {
            ui.horizontal_wrapped(|ui| {
                let field = ui.add_enabled(
                    self.connected,
                    kit::input(&mut self.text, 210.)
                        .char_limit(4096)
                        .hint_text(l.t("Text to send", "输入要发送的文本")),
                );
                line_ending(ui, "uart-line-ending", &mut self.ending);
                let enter =
                    field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                if kit::primary_enabled(ui, self.connected, l.t("Send", "发送")).clicked()
                    || (enter && self.connected)
                {
                    let mut bytes = std::mem::take(&mut self.text).into_bytes();
                    bytes.extend_from_slice(self.ending.bytes());
                    self.command(Command::Write(bytes));
                    field.request_focus();
                }
            });
        }
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        probe: Option<&ProbeInfo>,
        l: Language,
        height: Option<f32>,
    ) {
        if height.is_none() {
            kit::page_title(
                ui,
                "UART (CDC)",
                l.t(
                    "Interactive serial terminal, termios line settings, recording and local PTY / TCP bridges.",
                    "交互式串口终端、termios 帧配置、数据录制与本地 PTY / TCP 桥接。",
                ),
            );
        }
        let probe_id = probe.map(|probe| probe.id.clone());
        if self.probe != probe_id {
            self.probe = probe_id;
            if self.worker.is_none() {
                self.port.clear();
            }
            self.next_refresh = Instant::now();
        }
        if Instant::now() >= self.next_refresh && self.worker.is_none() {
            self.refresh(ui.ctx());
        }
        let associated =
            |port: &SerialPortInfo| probe.is_some_and(|probe| uart::belongs_to(port, probe));
        if self.port.is_empty()
            || (self.worker.is_none() && !self.ports.iter().any(|port| port.port_name == self.port))
        {
            self.port = self
                .ports
                .iter()
                .find(|port| associated(port))
                .map_or_else(String::new, |port| port.port_name.clone());
        }
        if height.is_some() {
            self.connection_controls(ui, probe, l);
            self.console_panel(ui, l, height);
        } else {
            kit::card(ui, l.t("Serial connection", "串口连接"), |ui| {
                self.connection_controls(ui, probe, l);
            });
            kit::columns(ui, 0.66, 760., |index, ui| {
                if index == 0 {
                    kit::card(ui, l.t("Console", "控制台"), |ui| {
                        self.console_panel(ui, l, None);
                    });
                } else {
                    self.endpoints_panel(ui, l);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uart_local_echo_expands_lone_cr_to_crlf() {
        assert_eq!(echo_bytes(b"ls\r"), b"ls\r\n");
        assert_eq!(echo_bytes(b"ls\r\n"), b"ls\r\n");
        assert_eq!(echo_bytes(b"abc"), b"abc");
    }

    #[cfg(unix)]
    #[test]
    fn uart_terminal_sends_raw_keys_and_mirrors_local_echo() {
        use egui::{Event, Key, Modifiers};
        use serialport::SerialPort;
        use std::io::Read;
        let (mut peer, tty) = serialport::TTYPort::pair().unwrap();
        peer.set_timeout(Duration::from_secs(1)).unwrap();
        let slave_path = tty.name().unwrap();
        let _keep_open = tty;
        let ctx = egui::Context::default();
        let mut state = State {
            terminal: true,
            key_options: TerminalKeyOptions {
                local_echo: true,
                ..Default::default()
            },
            ..Default::default()
        };
        state.test_connect(&ctx, slave_path);
        let deadline = Instant::now() + Duration::from_secs(2);
        while !state.connected && Instant::now() < deadline {
            state.poll();
            thread::yield_now();
        }
        assert!(state.connected);
        let _ = ctx.run(
            egui::RawInput {
                modifiers: Modifiers::NONE,
                events: vec![
                    Event::Text("hi".into()),
                    Event::Key {
                        key: Key::Enter,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| state.send_terminal_keys(ui));
            },
        );
        let mut received = [0u8; 3];
        peer.read_exact(&mut received).unwrap();
        assert_eq!(&received, b"hi\r");
        assert_eq!(state.test_output(), b"hi\r\n");
        state.shutdown();
    }
}
