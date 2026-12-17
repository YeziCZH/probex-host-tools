// SPDX-License-Identifier: BSD-3-Clause

use std::{
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, Receiver, Sender},
        Arc, Mutex,
    },
};

use eframe::egui;
use probex_core::util::Progress;
use probex_runtime::RuntimeClient;
use serde::{Deserialize, Serialize};

use crate::{
    daemon_control::DaemonSession,
    pinout::Mode as PinoutMode,
    shared::{
        prefs::{
            desktop_preference_path, preference_path, read_json_preferences, DesktopSeed, Language,
            PreferenceWriter, Theme,
        },
        probe_host::{PollUpdate, ProbeHost},
        standalone::{StandaloneShell, StandaloneTool},
        transfer_ui::{Transfer, TransferKind},
    },
    spi, ui_kit as kit,
};

mod actions;
mod ui;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
pub enum SpiAction {
    Identify,
    Program,
    Qe(bool),
    Protect(bool),
}

enum SpiMessage {
    Identified(String, Option<u64>, Result<spi::Discovery, String>),
    Progress(Progress),
    Done(Result<(), String>),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SpiPreferences {
    pub language: Language,
    pub theme: Theme,
    pub use_native_decorations: bool,
    pub vendor: Option<String>,
    pub chip_model: Option<(String, String)>,
    pub image_path: String,
    pub address: String,
    pub length: String,
    pub clock_hz: u32,
}

impl Default for SpiPreferences {
    fn default() -> Self {
        Self {
            language: Language::English,
            theme: Theme::Warm,
            use_native_decorations: false,
            vendor: None,
            chip_model: None,
            image_path: String::new(),
            address: "0x0".to_owned(),
            length: "0x1000".to_owned(),
            clock_hz: 0,
        }
    }
}

impl SpiPreferences {
    pub fn load_or_seed(path: Option<&Path>, desktop_path: Option<&Path>) -> Self {
        if let Some(saved) = read_json_preferences::<Self>(path) {
            return saved;
        }
        let mut prefs = Self::default();
        if let Some(seed) = DesktopSeed::load(desktop_path) {
            prefs.language = seed.language;
            prefs.theme = seed.theme;
            prefs.use_native_decorations = seed.use_native_decorations;
            if let Some(ws) = seed.first_non_empty_spi() {
                if !ws.spi_image.trim().is_empty() {
                    prefs.image_path = ws.spi_image.clone();
                }
                if !ws.spi_address.trim().is_empty() {
                    prefs.address = ws.spi_address.clone();
                }
                if let Some(clock) = ws.spi_clock {
                    prefs.clock_hz = clock;
                }
            }
        }
        prefs
    }
}

pub struct SpiApp {
    pub host: ProbeHost,
    pub prefs: SpiPreferences,
    prefs_writer: PreferenceWriter<SpiPreferences>,
    pub chip: Option<usize>,
    pub model_query: String,
    pub detected: Option<spi::Discovery>,
    pub transfer: Option<Transfer>,
    pub last_transfer: Option<Transfer>,
    rx: Receiver<SpiMessage>,
    tx: Sender<SpiMessage>,
}

impl SpiApp {
    pub fn with_daemon(
        ctx: &egui::Context,
        prefs: SpiPreferences,
        daemon: DaemonSession,
        prefs_path: Option<PathBuf>,
        prefs_error: Arc<Mutex<Option<String>>>,
    ) -> Self {
        let chip = prefs.chip_model.as_ref().and_then(|(vendor, model)| {
            spi::chips()
                .iter()
                .position(|c| c.vendor == *vendor && c.model == *model)
        });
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
            chip,
            model_query: String::new(),
            detected: None,
            transfer: None,
            last_transfer: None,
            rx,
            tx,
        }
    }

    pub fn for_test(ctx: &egui::Context, runtime: RuntimeClient, prefs: SpiPreferences) -> Self {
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
        prefs: SpiPreferences,
        daemon: DaemonSession,
    ) -> StandaloneShell<Self> {
        let prefs_error = Arc::new(Mutex::new(None));
        let app = Self::with_daemon(
            ctx,
            prefs,
            daemon,
            preference_path("spi-programmer.json"),
            prefs_error.clone(),
        );
        StandaloneShell::new(ctx, app, prefs_error)
    }

    pub fn spi_available(&self) -> bool {
        self.host.hardware.as_ref().is_some_and(|info| {
            info.available_spi()
                .and_then(|caps| caps.clocks(spi::Mode::Nor))
                .is_some()
        })
    }

    pub fn spi_clocks(&self) -> Vec<u32> {
        self.host
            .hardware
            .as_ref()
            .and_then(|info| info.available_spi())
            .and_then(|caps| caps.clocks(spi::Mode::Nor))
            .map_or_else(Vec::new, |(minimum, maximum)| {
                kit::clock_range(minimum, maximum)
            })
    }

    pub fn transfer_busy(&self) -> bool {
        self.transfer.as_ref().is_some_and(|job| job.running)
    }

    fn sync_chip_to_prefs(&mut self) {
        self.prefs.chip_model = self.chip.map(|idx| {
            let entry = &spi::chips()[idx];
            (entry.vendor.clone(), entry.model.clone())
        });
    }
}

impl StandaloneTool for SpiApp {
    fn icon(&self) -> kit::icons::Icon {
        kit::icons::Icon::SpiNor
    }

    fn window_title(&self, l: Language) -> &'static str {
        l.t("SPI NOR Programmer", "SPI NOR 烧录器")
    }

    fn about_product_name(&self) -> &'static str {
        "ProbeX SPI NOR Programmer"
    }

    fn tool_tag(&self) -> &'static str {
        "ProbeX Flash Utility · Tunnel 0x11"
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
        self.sync_chip_to_prefs();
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
        self.host.tasks.cancel(task_id);
        if let Some(job) = &mut self.transfer {
            if job.task_id == Some(task_id) {
                job.fpga_confirmation = None;
            }
        }
    }

    fn emergency_stop(&mut self) {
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
        PinoutMode::Spi
    }

    fn render_main(&mut self, ui: &mut egui::Ui, l: Language) {
        self.render_workspace(ui, l);
    }

    fn render_help(&self, ui: &mut egui::Ui, l: Language) {
        self.render_spi_help(ui, l);
    }

    fn render_about_notices(&self, ui: &mut egui::Ui, l: Language) {
        self.render_spi_notices(ui, l);
    }

    fn handle_dropped_file(&mut self, path: &Path) {
        let l = self.prefs.language;
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("bin"))
        {
            self.prefs.image_path = path.display().to_string();
            self.save_prefs();
            self.host.note = l
                .t(
                    "Loaded .bin image for SPI NOR programming.",
                    "已载入 SPI NOR 的 .bin 镜像。",
                )
                .to_owned();
        } else {
            self.host.error = Some(
                l.t(
                    "Direct SPI NOR expects a .bin firmware/bitstream image.",
                    "SPI NOR 直烧需要 .bin 格式镜像。",
                )
                .to_owned(),
            );
        }
    }

    fn poll_tool(&mut self, _ctx: &egui::Context, update: PollUpdate) {
        if update.selection_changed {
            self.detected = None;
        }
        while let Ok(message) = self.rx.try_recv() {
            match message {
                SpiMessage::Identified(id, task_id, result) => {
                    if let Some(task_id) = task_id {
                        self.host
                            .tasks
                            .finish(task_id, result.as_ref().map(|_| ()).map_err(Clone::clone));
                        self.host.pending = false;
                    }
                    if id == self.host.selected {
                        match result {
                            Ok(discovery) => {
                                self.detected = Some(discovery);
                                self.host.error = None;
                            }
                            Err(err) => {
                                self.host.error = Some(err);
                            }
                        }
                    }
                }
                SpiMessage::Progress(event) => {
                    if let Some(job) = &mut self.transfer {
                        job.apply_progress(event);
                    }
                }
                SpiMessage::Done(result) => {
                    self.host.pending = false;
                    if let Some(job) = &mut self.transfer {
                        if let Some(task_id) = job.task_id {
                            self.host.tasks.finish(task_id, result.clone());
                        }
                        job.finish(result);
                    }
                }
            }
        }
    }

    fn shutdown_tool(&mut self) {
        self.emergency_stop();
        self.save_prefs();
        self.prefs_writer.finish();
    }
}

pub fn load_preferences() -> SpiPreferences {
    SpiPreferences::load_or_seed(
        preference_path("spi-programmer.json").as_deref(),
        desktop_preference_path().as_deref(),
    )
}
