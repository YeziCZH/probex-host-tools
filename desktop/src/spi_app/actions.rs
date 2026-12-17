// SPDX-License-Identifier: BSD-3-Clause

use std::{path::Path, thread};

use probex_core::{util::read_bounded_file, util::Progress};

use super::*;
use crate::{
    shared::form::parse_u32,
    task_manager::{run_worker, TaskKind},
};

impl SpiApp {
    pub fn start_action(&mut self, action: SpiAction) {
        self.host.error = None;
        let clocks = self.spi_clocks();
        let Some(hz) = kit::selected_clock(self.prefs.clock_hz, &clocks) else {
            return;
        };
        let profile = self.chip.map(|index| &spi::chips()[index]);
        let tx = self.tx.clone();
        if matches!(action, SpiAction::Identify) {
            let Ok(debugger) = self.host.active_usb().map(str::to_owned) else {
                self.host.error = Some(
                    self.prefs
                        .language
                        .t("Select a ProbeX debugger.", "请先选择一个 ProbeX 调试器。")
                        .to_owned(),
                );
                return;
            };
            let task = match self.host.tasks.begin_probe(
                &debugger,
                TaskKind::Identify,
                "Identify SPI NOR",
                false,
            ) {
                Ok((id, _)) => id,
                Err(active) => {
                    let busy_label = self.prefs.language.t("Probe is busy", "探针正忙");
                    self.host.error = Some(format!("{busy_label} · {}", active.label));
                    return;
                }
            };
            self.host.pending = true;
            let runtime = self.host.runtime.clone();
            self.detected = None;
            thread::spawn(move || {
                let result = run_worker(|| {
                    let mut bus = spi::open_flash(&runtime, &debugger, hz, profile)?;
                    let discovery = bus.discover()?;
                    bus.close()?;
                    Ok(discovery)
                });
                let _ = tx.send(SpiMessage::Identified(debugger, Some(task), result));
            });
            return;
        }
        if profile.is_none() && self.prefs.vendor.is_some() {
            self.host.error = Some(
                self.prefs
                    .language
                    .t("Select a Flash model.", "请选择 Flash 型号。")
                    .into(),
            );
            return;
        }
        let Ok(id) = self.host.active_usb().map(str::to_owned) else {
            self.host.error = Some(
                self.prefs
                    .language
                    .t("Select a ProbeX debugger.", "请先选择一个 ProbeX 调试器。")
                    .to_owned(),
            );
            return;
        };
        let label = match action {
            SpiAction::Identify => "Identify SPI NOR".to_string(),
            SpiAction::Program => format!("Program SPI NOR {}", self.prefs.image_path.trim()),
            SpiAction::Qe(enabled) => format!("SPI NOR QE {}", u8::from(enabled)),
            SpiAction::Protect(enabled) => format!("SPI NOR protect {}", u8::from(enabled)),
        };
        let (task_id, cancel) =
            match self
                .host
                .tasks
                .begin_probe(&id, TaskKind::SpiOperation, label, true)
            {
                Ok(started) => started,
                Err(active) => {
                    let busy_label = self.prefs.language.t("Probe is busy", "探针正忙");
                    self.host.error = Some(format!("{busy_label} · {}", active.label));
                    return;
                }
            };
        self.host.pending = true;
        self.transfer = Some(Transfer::new(TransferKind::SpiNor, task_id, "Attach"));
        let (path, addr, length) = (
            self.prefs.image_path.clone(),
            self.prefs.address.clone(),
            self.prefs.length.clone(),
        );
        let runtime = self.host.runtime.clone();
        thread::spawn(move || {
            let result = run_worker(|| {
                cancel.check()?;
                let mut bus = spi::open_flash(&runtime, &id, hz, profile)?;
                bus.set_cancel_flag(Some(cancel.flag()));
                let discovery = bus.discover()?;
                let jedec = discovery.id;
                let _ = tx.send(SpiMessage::Identified(
                    id.clone(),
                    None,
                    Ok(discovery.clone()),
                ));
                let _ = tx.send(SpiMessage::Progress(Progress::Message(format!(
                    "JEDEC {jedec:02X?}"
                ))));
                let chip = discovery.programming_chip(profile)?;
                let _ = tx.send(SpiMessage::Progress(Progress::Message(format!(
                    "{} {}",
                    chip.vendor, chip.model
                ))));
                match action {
                    SpiAction::Identify => unreachable!("read-only identification returns above"),
                    SpiAction::Program => {
                        let path = Path::new(path.trim());
                        if !path
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("bin"))
                        {
                            return Err("Direct SPI NOR expects a .bin image".into());
                        }
                        let bytes = read_bounded_file(path, chip.capacity as usize)?;
                        bus.program(&chip, parse_u32(&addr)?, &bytes, |event| {
                            let _ = tx.send(SpiMessage::Progress(event));
                        })?;
                    }
                    SpiAction::Qe(enable) => {
                        let result = bus.qe(&chip, enable)?;
                        let _ = tx.send(SpiMessage::Progress(Progress::Message(format!(
                            "QE = {}",
                            u8::from(result)
                        ))));
                    }
                    SpiAction::Protect(lock) => {
                        bus.protect(&chip, parse_u32(&addr)?, parse_u32(&length)?, lock)?
                    }
                }
                let _ = tx.send(SpiMessage::Progress(Progress::Stage("Verify", 1, 1)));
                bus.close()
            });
            let _ = tx.send(SpiMessage::Done(result));
        });
    }
}
