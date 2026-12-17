// SPDX-License-Identifier: BSD-3-Clause

use super::*;
use crate::app::async_ops::Operation;
use std::path::Path;

fn basename_only(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Path::new(trimmed)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

fn sanitize_text(raw: &str) -> String {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|value| value.to_string_lossy().into_owned())
        .filter(|value| !value.is_empty());
    match home {
        Some(home) => raw.replace(&home, "~"),
        None => raw.to_owned(),
    }
}

impl App {
    pub(crate) fn diagnostic_bundle(&self) -> serde_json::Value {
        let probes: Vec<_> = self
            .devices
            .iter()
            .map(|dev| {
                serde_json::json!({
                    "id": dev.id,
                    "label": dev.label,
                    "vid_pid": format!("{:04X}:{:04X}", dev.vendor_id, dev.product_id),
                    "has_serial": dev.serial_number.as_deref().is_some_and(|s| !s.is_empty()),
                    "selected": dev.id == self.selected,
                })
            })
            .collect();

        let hardware = self.hardware.as_ref().map(|info| {
            let tunnels: Vec<_> = info
                .tunnels
                .iter()
                .map(|&(id, major, minor)| format!("0x{id:02X}:v{major}.{minor}"))
                .collect();
            let clocks: Vec<_> = [
                (1u8, "riscv_jtag"),
                (2, "riscv_cjtag"),
                (3, "arm_swd"),
                (4, "arm_jtag"),
                (5, "wch_sdi"),
                (6, "wch_rvswd"),
            ]
            .into_iter()
            .filter_map(|(kind, name)| {
                info.support
                    .transport_clocks(kind)
                    .iter()
                    .max()
                    .map(|&max_hz| serde_json::json!({ "transport": name, "max_hz": max_hz }))
            })
            .collect();
            serde_json::json!({
                "usb_protocol": info.version,
                "firmware": info.build.as_ref().map(|build| serde_json::json!({
                    "profile": build.profile_name,
                    "version": build.version,
                    "hardware_version": build.hardware_version,
                })),
                "tunnels": tunnels,
                "transports": clocks,
                "has_native_debug": info.native_debug.is_some(),
                "electrical": info.electrical.as_ref().map(|cap| serde_json::json!({
                    "min_vref_mv": cap.min_vref_mv,
                    "max_vref_mv": cap.max_vref_mv,
                    "supports_measurement": cap.supports_measurement,
                    "supports_preset_config": cap.supports_preset_config,
                    "supports_loss_detection": cap.supports_loss_detection,
                })),
                "voltage": info.voltage.map(|v| serde_json::json!({
                    "preset": v.preset_label,
                    "vref_valid": v.vref_valid,
                    "vref_mv": v.vref_mv,
                    "io_mv": v.io_mv,
                    "voltage_matched": v.voltage_matched,
                    "port_enabled": v.port_enabled,
                })),
                "transport_status": info.status.map(|status| serde_json::json!({
                    "configured": status.configured,
                    "transport": status.transport,
                    "clock_hz": status.clock_hz,
                })),
            })
        });

        let usb_diagnostics = self
            .usb_diagnostics
            .as_ref()
            .filter(|(probe, _)| probe == &self.selected)
            .map(|(_, diag)| {
                serde_json::json!({
                    "vendor_out_retries": diag.vendor_out_retries,
                    "vendor_zlp_retries": diag.vendor_zlp_retries,
                    "vendor_tx_watchdogs": diag.vendor_tx_watchdogs,
                    "cdc_out_retries": diag.cdc_out_retries,
                    "cdc_zlp_retries": diag.cdc_zlp_retries,
                    "cdc_tx_watchdogs": diag.cdc_tx_watchdogs,
                    "uptime_ms": diag.uptime_ms,
                })
            });

        let recent_tasks: Vec<_> = self
            .mission
            .tasks
            .history()
            .rev()
            .take(20)
            .map(|task| {
                serde_json::json!({
                    "kind": format!("{:?}", task.kind),
                    "label": task.label,
                    "state": format!("{:?}", task.state),
                    "elapsed_ms": task.elapsed.as_millis() as u64,
                    "detail": sanitize_text(&task.detail),
                })
            })
            .collect();

        let recent_activity: Vec<_> = self
            .mission
            .activity
            .iter()
            .rev()
            .take(30)
            .map(|entry| {
                serde_json::json!({
                    "kind": entry.kind,
                    "tool": entry.tool,
                    "ok": entry.ok,
                    "summary": sanitize_text(&entry.summary),
                })
            })
            .collect();

        serde_json::json!({
            "schema_version": 1,
            "app_version": crate::shared::APP_VERSION,
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "runtime_mode": if self.runtime.is_daemon() { "daemon" } else { "direct" },
            "ui": {
                "language": if self.prefs.language == Language::Chinese { "zh-CN" } else { "en" },
                "theme": self.prefs.theme.name(Language::English),
                "cjk_font_loaded": self.cjk,
                "console_dock_open": self.prefs.console_dock_open,
                "active_page": self.page.title(Language::English),
            },
            "probes": probes,
            "hardware": hardware,
            "usb_diagnostics": usb_diagnostics,
            "targets": {
                "programmer": self.program_target.label(),
                "gdb": self.gdb_target.label(),
                "rtt": self.rtt_target.label(),
                "firmware_file": basename_only(self.current_program_image()),
                "svd_file": basename_only(&self.svd),
            },
            "recent_error": self.error.as_deref().map(sanitize_text),
            "recent_tasks": recent_tasks,
            "recent_broker_activity": recent_activity,
        })
    }

    pub(crate) fn export_diagnostics(&mut self) {
        if self.async_ops.in_flight(Operation::DiagnosticExport) {
            return;
        }
        let l = self.prefs.language;
        let Some(path) = rfd::FileDialog::new()
            .set_title(l.t("Export diagnostic bundle", "导出诊断包"))
            .add_filter("ProbeX Diagnostics", &["json"])
            .set_file_name("probex-diagnostics.json")
            .save_file()
        else {
            return;
        };
        let payload = match serde_json::to_vec_pretty(&self.diagnostic_bundle()) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.error = Some(format_error(error));
                return;
            }
        };
        self.run_async(
            Operation::DiagnosticExport,
            move || std::fs::write(&path, &payload).map_err(format_error),
            move |app, result| match result {
                Ok(()) => {
                    app.note = app
                        .prefs
                        .language
                        .t("Diagnostic bundle exported.", "诊断包已导出。")
                        .into();
                }
                Err(error) => app.error = Some(error),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_bundle_sanitizes_local_paths_and_captures_hardware() {
        let ctx = egui::Context::default();
        let mut app = crate::app::e2e_tests::mock_app(&ctx);
        app.program_mode = ProgrammerMode::Cortex;
        app.cortex.firmware = "/home/tester/private-project/build/app.elf".into();
        app.svd = "/home/tester/vendor/STM32F407.svd".into();
        let home = std::env::var("HOME").unwrap_or_else(|_| "/home/tester".into());
        app.error = Some(format!("Failed reading {home}/secret/example.bin"));

        let bundle = app.diagnostic_bundle();
        assert_eq!(bundle["schema_version"], 1);
        assert_eq!(
            bundle["app_version"],
            option_env!("PROBEX_BUNDLE_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(bundle["targets"]["firmware_file"], "app.elf");
        assert_eq!(bundle["targets"]["svd_file"], "STM32F407.svd");
        assert_eq!(
            bundle["recent_error"],
            "Failed reading ~/secret/example.bin"
        );
        let serialized = serde_json::to_string(&bundle).unwrap();
        assert!(
            !serialized.contains("/home/tester/private-project"),
            "diagnostic bundle leaked full firmware path: {serialized}"
        );
    }
}
