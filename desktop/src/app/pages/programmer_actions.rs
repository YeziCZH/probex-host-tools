// SPDX-License-Identifier: BSD-3-Clause

use super::super::*;

impl App {
    fn has_programmer_backend(&self) -> bool {
        self.program_mode == ProgrammerMode::Hpm
            || self.cortex.loader.is_some()
            || self.cortex.code_flash().is_some()
            || self.cortex.sequence_flash().is_some()
    }

    pub(crate) fn current_program_image(&self) -> &str {
        if self.program_mode == ProgrammerMode::Hpm {
            &self.hpm_image
        } else {
            &self.cortex.firmware
        }
    }

    fn program_image_ready(&self) -> bool {
        self.program_target.target().is_some()
            && self.has_programmer_backend()
            && !self.current_program_image().trim().is_empty()
    }

    pub(crate) fn can_program_image(&self) -> bool {
        self.program_image_ready()
            && !self.transfer_busy()
            && self.hardware.is_some()
            && !self.selected.is_empty()
            && !self.pending
    }

    pub(crate) fn can_validate_program_image(&self) -> bool {
        self.program_image_ready()
            && !self.transfer_busy()
            && !self
                .async_ops
                .in_flight(crate::app::async_ops::Operation::ValidateImage)
    }

    pub(crate) fn program_image(&mut self) {
        if !self.can_program_image() {
            return;
        }
        let image = if self.program_mode == ProgrammerMode::Hpm {
            &self.hpm_image
        } else {
            &self.cortex.firmware
        };
        if !self
            .file_watch
            .request_program(Path::new(image.trim()), self.action_context())
        {
            self.start_program_image();
        }
    }

    fn start_program_image(&mut self) {
        if self.program_mode == ProgrammerMode::Hpm {
            self.error = self.start_hpm().err();
        } else {
            self.start_cortex();
        }
    }

    pub(crate) fn program_staged_image(&mut self, image: tempfile::NamedTempFile) -> Option<u64> {
        let input = if self.program_mode == ProgrammerMode::Hpm {
            &mut self.hpm_image
        } else {
            &mut self.cortex.firmware
        };
        let original = std::mem::replace(input, image.path().display().to_string());
        self.start_program_image();
        if self.program_mode == ProgrammerMode::Hpm {
            self.hpm_image = original;
        } else {
            self.cortex.firmware = original;
        }
        let job = self.transfer.as_mut()?;
        job.staged_image = Some(image);
        job.task_id
    }

    pub(crate) fn validate_program_image(&mut self) {
        if self.can_validate_program_image() {
            if self.program_mode == ProgrammerMode::Hpm {
                self.validate_hpm();
            } else {
                self.validate_cortex();
            }
        }
    }

    pub(crate) fn programmer_actions(&mut self, ctx: &egui::Context, corners: egui::CornerRadius) {
        let l = self.prefs.language;
        let visuals = &ctx.style().visuals;
        egui::TopBottomPanel::bottom("cortex-actions")
            .frame(
                egui::Frame::new()
                    .fill(visuals.window_fill)
                    .stroke(visuals.window_stroke)
                    .corner_radius(corners)
                    .inner_margin(egui::Margin::symmetric(10, 5)),
            )
            .show(ctx, |ui| {
                let hpm = self.program_mode == ProgrammerMode::Hpm;
                let validating = self
                    .async_ops
                    .in_flight(crate::app::async_ops::Operation::ValidateImage);
                let has_loader = self.has_programmer_backend();
                let valid = self.program_image_ready();
                let enabled = !self.transfer_busy() && valid;
                let needs_pack = self.cortex.catalog.as_ref().is_some_and(|catalog| {
                    let device = &catalog.devices[self.cortex.device];
                    device.banks.is_empty()
                        && device.dfp_flash.is_empty()
                        && device.pack_url.is_some()
                        && probex_cortex::catalog::is_cortex_m(&device.core)
                });
                let status = if validating {
                    l.t("Validating image…", "正在校验镜像…")
                } else if !hpm && self.cortex.metadata_only() {
                    l.t(
                        "Flash programming is unavailable for this target.",
                        "此目标暂无烧录后端。",
                    )
                } else if !hpm && needs_pack {
                    l.t(
                        "Load the device's DFP to enable programming.",
                        "载入该设备的 DFP 后可配置烧录。",
                    )
                } else if !has_loader {
                    l.t(
                        "Select a Flashloader or board profile.",
                        "请选择烧录算法或板卡档案。",
                    )
                } else if !valid {
                    l.t("Select a firmware image to continue.", "请选择固件镜像。")
                } else if self.selected.is_empty() {
                    l.t(
                        "Select a debugger to program the target.",
                        "请选择用于烧录的调试器。",
                    )
                } else if self.pending {
                    l.t("Checking the debugger…", "正在检测调试器…")
                } else {
                    ""
                };
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::primary_enabled(
                        ui,
                        self.can_program_image(),
                        l.t("Program & Verify", "烧录并校验"),
                    )
                    .clicked()
                    {
                        self.program_image();
                    }
                    if ui
                        .add_enabled(
                            enabled && !validating,
                            egui::Button::new(l.t("Validate", "校验配置")),
                        )
                        .clicked()
                    {
                        self.validate_program_image();
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if !status.is_empty() {
                            ui.add(egui::Label::new(egui::RichText::new(status).weak()).truncate());
                        } else if let Some(info) = self.workbench.inspected() {
                            let ready = format!(
                                "{} · {} · {} {} · CRC32 {:08X}",
                                l.t("Ready", "就绪"),
                                super::programmer_map::format_bytes(info.total_bytes),
                                info.segments.len(),
                                l.t("seg", "段"),
                                info.crc32,
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(ready).monospace().small().weak(),
                                )
                                .truncate(),
                            );
                        }
                    });
                });
            });
    }
}
