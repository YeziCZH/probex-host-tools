// SPDX-License-Identifier: BSD-3-Clause

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc, Mutex,
    },
    thread,
};

use eframe::egui;
use probex_core::util::Progress;
use probex_runtime::RuntimeClient;
use serde::{Deserialize, Serialize};

use crate::{
    daemon_control::DaemonSession,
    fpga,
    pinout::Mode as PinoutMode,
    shared::{
        form::{fpga_mode_label, fpga_preview_lines},
        prefs::{
            desktop_preference_path, preference_path, read_json_preferences, DesktopSeed, Language,
            PreferenceWriter, Theme,
        },
        probe_host::{PollUpdate, ProbeHost},
        standalone::{StandaloneShell, StandaloneTool},
        transfer_ui::{Transfer, TransferKind},
    },
    task_manager::{run_worker, TaskKind},
    ui_kit as kit,
};

mod board_ui;
mod control_ui;
mod xvc_ui;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FpgaTab {
    #[default]
    Boards,
    Xvc,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FpgaPreferences {
    pub language: Language,
    pub theme: Theme,
    pub use_native_decorations: bool,
    pub tab: FpgaTab,
    pub board_id: String,
    pub image_path: String,
    pub secondary_image: String,
    pub bridge_path: String,
    pub offset: String,
    pub clock_hz: u32,
    pub xvc_port: u16,
    pub xvc_hz: u32,
}

impl Default for FpgaPreferences {
    fn default() -> Self {
        let default_board = &fpga::boards()[0];
        Self {
            language: Language::English,
            theme: Theme::Warm,
            use_native_decorations: false,
            tab: FpgaTab::Boards,
            board_id: default_board.board_id.clone(),
            image_path: String::new(),
            secondary_image: String::new(),
            bridge_path: String::new(),
            offset: "0x0".to_owned(),
            clock_hz: default_board.default_hz,
            xvc_port: 2542,
            xvc_hz: 1_000_000,
        }
    }
}

impl FpgaPreferences {
    pub fn load_or_seed(path: Option<&Path>, desktop_path: Option<&Path>) -> Self {
        if let Some(saved) = read_json_preferences::<Self>(path) {
            return saved;
        }
        let mut prefs = Self::default();
        if let Some(seed) = DesktopSeed::load(desktop_path) {
            prefs.language = seed.language;
            prefs.theme = seed.theme;
            prefs.use_native_decorations = seed.use_native_decorations;
            if let Some(ws) = seed.first_non_empty_fpga() {
                if !ws.fpga_image.trim().is_empty() {
                    prefs.image_path = ws.fpga_image.clone();
                }
                if ws.fpga_clock != 0 {
                    prefs.clock_hz = ws.fpga_clock;
                }
            }
        }
        prefs
    }
}

enum FpgaMessage {
    Progress(Progress),
    Confirm(fpga::FlashPreview, mpsc::Sender<()>),
    Cancelled,
    Done(Result<(), String>),
    XvcStatus(String),
    XvcDone(Result<(), String>),
}

pub struct FpgaApp {
    pub host: ProbeHost,
    pub prefs: FpgaPreferences,
    prefs_writer: PreferenceWriter<FpgaPreferences>,
    pub board: usize,
    pub board_query: String,
    pub mode: fpga::Mode,
    pub isolated: bool,
    pub level_shifter: bool,
    pub efinity_target: fpga::EfinityFlashTarget,
    pub arria_slot: fpga::ArriaBootSlot,
    pub scu35_slot: fpga::Scu35Slot,
    pub nor_lane: fpga::NorLane,
    pub transfer: Option<Transfer>,
    pub last_transfer: Option<Transfer>,
    pub xvc_task: Option<u64>,
    pub xvc_worker: Option<(Arc<AtomicBool>, thread::JoinHandle<()>)>,
    pub xvc_status: String,
    rx: Receiver<FpgaMessage>,
    tx: Sender<FpgaMessage>,
}

impl FpgaApp {
    pub fn with_daemon(
        ctx: &egui::Context,
        mut prefs: FpgaPreferences,
        daemon: DaemonSession,
        prefs_path: Option<PathBuf>,
        prefs_error: Arc<Mutex<Option<String>>>,
    ) -> Self {
        let boards = fpga::boards();
        let board = boards
            .iter()
            .position(|entry| entry.board_id == prefs.board_id)
            .unwrap_or(0);
        let selected_board = &boards[board];
        prefs.board_id = selected_board.board_id.clone();
        let mode = selected_board
            .modes()
            .next()
            .unwrap_or(fpga::Mode::JtagSram);
        if prefs.clock_hz == 0 {
            prefs.clock_hz = selected_board.suggested_hz(mode);
        }
        let (tx, rx) = mpsc::channel();
        let error_slot = prefs_error;
        let ctx_err = ctx.clone();
        let writer = PreferenceWriter::new(prefs_path, move |err| {
            if let Ok(mut guard) = error_slot.lock() {
                *guard = Some(err);
            }
            ctx_err.request_repaint();
        });
        Self {
            host: ProbeHost::with_daemon(ctx, daemon),
            prefs,
            prefs_writer: writer,
            board,
            board_query: String::new(),
            mode,
            isolated: false,
            level_shifter: false,
            efinity_target: fpga::EfinityFlashTarget::default(),
            arria_slot: fpga::ArriaBootSlot::default(),
            scu35_slot: fpga::Scu35Slot::default(),
            nor_lane: fpga::NorLane::default(),
            transfer: None,
            last_transfer: None,
            xvc_task: None,
            xvc_worker: None,
            xvc_status: String::new(),
            rx,
            tx,
        }
    }

    pub fn for_test(ctx: &egui::Context, runtime: RuntimeClient, prefs: FpgaPreferences) -> Self {
        Self::with_daemon(
            ctx,
            prefs,
            DaemonSession::for_test(runtime),
            None,
            Arc::new(Mutex::new(None)),
        )
    }

    pub fn build_shell(
        ctx: &egui::Context,
        prefs: FpgaPreferences,
        daemon: DaemonSession,
    ) -> StandaloneShell<Self> {
        let prefs_error = Arc::new(Mutex::new(None));
        let app = Self::with_daemon(
            ctx,
            prefs,
            daemon,
            preference_path("fpga-programmer.json"),
            prefs_error.clone(),
        );
        StandaloneShell::new(ctx, app, prefs_error)
    }

    pub fn fpga_clocks(&self, ceiling: u32) -> Vec<u32> {
        let Some(hardware) = &self.host.hardware else {
            return Vec::new();
        };
        if !hardware
            .tunnels
            .iter()
            .any(|&(id, _, _)| id == probex_core::TUNNEL_JTAG)
        {
            return Vec::new();
        }
        let mut clocks: Vec<_> = hardware
            .support
            .transport_clocks(1)
            .iter()
            .copied()
            .filter(|&hz| hz > 0 && hz <= ceiling)
            .collect();
        clocks.sort_unstable();
        clocks.dedup();
        clocks
    }

    pub fn transfer_busy(&self) -> bool {
        self.transfer.as_ref().is_some_and(|job| job.running)
    }

    pub fn start_fpga(&mut self, board: &'static fpga::Board, action: fpga::Action) {
        let Some(debugger) = self.host.selected_probe().cloned() else {
            return;
        };
        let l = self.prefs.language;
        let external_level_shifter = self.level_shifter;
        let (tx, hz, image) = (
            self.tx.clone(),
            self.prefs.clock_hz,
            PathBuf::from(self.prefs.image_path.trim()),
        );
        let detect = matches!(&action, fpga::Action::Detect);
        let operation = if detect {
            l.t("Detect target", "探测目标")
        } else {
            fpga_mode_label(l, board, self.mode)
        };
        let identity = debugger
            .serial_number
            .as_deref()
            .filter(|serial| !serial.is_empty())
            .unwrap_or(&debugger.id);
        let mut events = vec![
            format!("{operation} · {} · {}", board.name, board.part),
            format!(
                "{} · {identity} · {} {hz} Hz",
                debugger.label,
                l.t("Requested clock", "请求时钟")
            ),
        ];
        if !detect {
            events.push(format!("{} · {}", l.t("Image", "镜像"), image.display()));
        }
        match &action {
            fpga::Action::ReplayEfinityFlash { bridge, target } => {
                events.push(format!(
                    "{} · {}",
                    l.t("JTAG bridge image", "JTAG 桥接镜像"),
                    bridge.display()
                ));
                events.push(format!(
                    "{} · {}",
                    l.t("SVF export target", "SVF 导出目标"),
                    target.export_name()
                ));
            }
            fpga::Action::ProgramDualNor {
                secondary,
                selected,
            } => {
                events.push(format!(
                    "{} · {}",
                    l.t("Secondary image", "辅片镜像"),
                    secondary.display()
                ));
                if self.mode == fpga::Mode::SpiFlash {
                    events.push(format!(
                        "{} · {}",
                        l.t("Selected NOR", "所选 NOR"),
                        selected.name()
                    ));
                }
            }
            fpga::Action::ProgramVersalQspi(lane) => {
                let controller = if *lane == fpga::NorLane::Primary {
                    "QSPI0"
                } else {
                    "QSPI1"
                };
                events.push(format!(
                    "{} · {controller}",
                    l.t("Selected NOR", "所选 NOR")
                ));
            }
            fpga::Action::Program(mode, offset) if mode.flash() && !board.embedded_flash() => {
                events.push(format!(
                    "{} · {offset:#010x}",
                    l.t("Requested offset", "请求偏移")
                ));
            }
            _ => {}
        }
        let (task_id, cancel) = match self.host.tasks.begin_probe(
            &debugger.id,
            TaskKind::FpgaOperation,
            format!("FPGA · {}", board.name),
            true,
        ) {
            Ok(started) => started,
            Err(active) => {
                let busy_label = l.t("Probe is busy", "探针正忙");
                self.host.error = Some(format!("{busy_label} · {}", active.label));
                return;
            }
        };
        let mut job = Transfer::new(
            TransferKind::Fpga,
            task_id,
            if detect { "Attach" } else { "Prepare" },
        );
        job.events = events;
        self.transfer = Some(job);
        let runtime = self.host.runtime.clone();
        thread::spawn(move || {
            let result = run_worker(|| {
                fpga::run_with_cancel(
                    board,
                    action,
                    &runtime,
                    &debugger,
                    hz,
                    &image,
                    external_level_shifter,
                    |preview| {
                        let (approve, answer) = mpsc::channel();
                        !cancel.is_cancelled()
                            && tx.send(FpgaMessage::Confirm(preview, approve)).is_ok()
                            && answer.recv().is_ok()
                            && !cancel.is_cancelled()
                    },
                    |event| {
                        let _ = tx.send(FpgaMessage::Progress(event));
                    },
                    Some(cancel.flag()),
                )
            });
            let completion = match result {
                Ok(fpga::RunOutcome::Complete) => FpgaMessage::Done(Ok(())),
                Ok(fpga::RunOutcome::Cancelled) => FpgaMessage::Cancelled,
                Err(error) => FpgaMessage::Done(Err(error)),
            };
            let _ = tx.send(completion);
        });
    }

    pub fn stop_xvc(&mut self) {
        if let Some((stop, _)) = &self.xvc_worker {
            stop.store(true, Ordering::Release);
        }
    }
}

impl StandaloneTool for FpgaApp {
    fn icon(&self) -> kit::icons::Icon {
        kit::icons::Icon::Fpga
    }

    fn window_title(&self, l: Language) -> &'static str {
        l.t("FPGA Programmer", "FPGA 烧录器")
    }

    fn about_product_name(&self) -> &'static str {
        "ProbeX FPGA Programmer"
    }

    fn tool_tag(&self) -> &'static str {
        "Raw JTAG · SPI Tunnel · Vivado XVC"
    }

    fn host(&self) -> &ProbeHost {
        &self.host
    }

    fn host_mut(&mut self) -> &mut ProbeHost {
        &mut self.host
    }

    fn language(&self) -> Language {
        self.prefs.language
    }

    fn theme(&self) -> Theme {
        self.prefs.theme
    }

    fn use_native_decorations(&self) -> bool {
        self.prefs.use_native_decorations
    }

    fn prefs_mut(&mut self) -> (&mut Language, &mut Theme, &mut bool) {
        (
            &mut self.prefs.language,
            &mut self.prefs.theme,
            &mut self.prefs.use_native_decorations,
        )
    }

    fn save_prefs(&mut self) {
        self.prefs.board_id = fpga::boards()[self.board].board_id.clone();
        self.prefs_writer.schedule(self.prefs.clone());
    }

    fn active_transfer_mut(&mut self) -> Option<&mut Transfer> {
        self.transfer.as_mut()
    }

    fn transfer_and_tasks_mut(
        &mut self,
    ) -> (
        Option<&mut Transfer>,
        &crate::task_manager::ProbeTaskManager,
    ) {
        (self.transfer.as_mut(), &self.host.tasks)
    }

    fn on_transfer_closed(&mut self, completed: Transfer) {
        self.last_transfer = Some(completed);
    }

    fn cancel_probe_task(&mut self, task_id: u64) {
        if let Some(kind) = self.host.tasks.cancel(task_id) {
            if kind == TaskKind::XvcBridge {
                self.stop_xvc();
            }
        }
        if let Some(job) = &mut self.transfer {
            if job.task_id == Some(task_id) {
                job.fpga_confirmation = None;
            }
        }
    }

    fn emergency_stop(&mut self) {
        self.stop_xvc();
        let active: Vec<u64> = self.host.tasks.probe_tasks().map(|task| task.id).collect();
        for task_id in active {
            self.cancel_probe_task(task_id);
        }
        self.host.note = self
            .language()
            .t("Cancellation requested.", "已发送停止请求。")
            .to_owned();
    }

    fn default_pinout_mode(&self) -> PinoutMode {
        if self.prefs.tab == FpgaTab::Boards && self.mode.spi() {
            PinoutMode::Spi
        } else {
            PinoutMode::Jtag
        }
    }

    fn has_header_tabs(&self) -> bool {
        true
    }

    fn render_header_tabs(&mut self, ui: &mut egui::Ui, l: Language) {
        let before = self.prefs.tab;
        ui.horizontal(|ui| {
            kit::segmented(
                ui,
                &mut self.prefs.tab,
                &[
                    (FpgaTab::Boards, l.t("Board programming", "板卡烧录")),
                    (FpgaTab::Xvc, "Vivado XVC"),
                ],
            );
        });
        if self.prefs.tab != before {
            self.save_prefs();
        }
    }

    fn render_main(&mut self, ui: &mut egui::Ui, l: Language) {
        match self.prefs.tab {
            FpgaTab::Boards => self.render_board_workspace(ui, l),
            FpgaTab::Xvc => self.render_xvc_workspace(ui, l),
        }
    }

    fn render_help(&self, ui: &mut egui::Ui, l: Language) {
        self.render_fpga_help(ui, l);
    }

    fn render_about_notices(&self, ui: &mut egui::Ui, l: Language) {
        self.render_fpga_notices(ui, l);
    }

    fn handle_dropped_file(&mut self, path: &Path) {
        let l = self.prefs.language;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if matches!(
            ext.as_str(),
            "bit"
                | "bin"
                | "fs"
                | "svf"
                | "pdi"
                | "rpd"
                | "jic"
                | "job"
                | "prg"
                | "jed"
                | "hex"
                | "img"
        ) {
            self.prefs.image_path = path.display().to_string();
            self.prefs.tab = FpgaTab::Boards;
            self.save_prefs();
            self.host.note = format!(
                "{} · {}",
                l.t("Loaded FPGA image", "已载入 FPGA 镜像"),
                path.display()
            );
        } else {
            self.host.error = Some(
                l.t(
                    "Unsupported file type for FPGA Programmer.",
                    "FPGA 烧录器不支持此文件格式。",
                )
                .to_owned(),
            );
        }
    }

    fn poll_tool(&mut self, _ctx: &egui::Context, _update: PollUpdate) {
        while let Ok(message) = self.rx.try_recv() {
            match message {
                FpgaMessage::Progress(event) => {
                    if let Some(job) = &mut self.transfer {
                        job.apply_progress(event);
                    }
                }
                FpgaMessage::Confirm(preview, approve) => {
                    if let Some(job) = &mut self.transfer {
                        let details = fpga_preview_lines(self.prefs.language, &preview);
                        job.step = "Confirm".into();
                        job.fpga_confirmation = Some((details, approve));
                    }
                }
                FpgaMessage::Cancelled => {
                    if let Some(mut completed) = self.transfer.take() {
                        if let Some(id) = completed.task_id {
                            self.host
                                .tasks
                                .finish(id, Err("Operation cancelled".into()));
                        }
                        completed.running = false;
                        self.last_transfer = Some(completed);
                    }
                    self.host.note = self
                        .prefs
                        .language
                        .t("Operation cancelled.", "操作已取消。")
                        .to_owned();
                }
                FpgaMessage::Done(result) => {
                    if let Some(job) = &mut self.transfer {
                        if let Some(id) = job.task_id {
                            self.host.tasks.finish(id, result.clone());
                        }
                        job.finish(result);
                    }
                }
                FpgaMessage::XvcStatus(status) => {
                    self.xvc_status = status;
                }
                FpgaMessage::XvcDone(result) => {
                    let task_id = self.xvc_task.take();
                    self.xvc_worker = None;
                    self.xvc_status = result.clone().err().unwrap_or_default();
                    if let Some(id) = task_id {
                        self.host.tasks.finish(id, result);
                    }
                }
            }
        }
    }

    fn shutdown_tool(&mut self) {
        self.emergency_stop();
        if let Some((stop, handle)) = self.xvc_worker.take() {
            stop.store(true, Ordering::Release);
            let _ = handle.join();
        }
        self.save_prefs();
        self.prefs_writer.finish();
    }
}

pub fn load_preferences() -> FpgaPreferences {
    FpgaPreferences::load_or_seed(
        preference_path("fpga-programmer.json").as_deref(),
        desktop_preference_path().as_deref(),
    )
}
