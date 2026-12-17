// SPDX-License-Identifier: BSD-3-Clause

use super::super::*;
use crate::app::async_ops::Operation;
use probex_cortex::development_boards::Board;

impl App {
    pub(crate) fn select_flash_method(&mut self, sequence: Option<usize>) {
        if let Some(index) = sequence {
            self.cortex.select_sequence(index);
        } else {
            self.error = self
                .select_cortex_device(self.cortex.device, Some(self.cortex.bank))
                .err();
        }
        self.reset_target_action_range();
    }

    pub(crate) fn select_cortex_device(
        &mut self,
        device: usize,
        bank: Option<usize>,
    ) -> Result<(), String> {
        self.target_actions.invalidate_confirmation();
        self.loader_generation = self.loader_generation.wrapping_add(1);
        self.loader_pending = false;
        let Some(bank) = self.cortex.select(device, bank)? else {
            return Ok(());
        };
        let catalog = self
            .cortex
            .catalog
            .clone()
            .ok_or("Missing target catalog")?;
        let generation = self.loader_generation;
        let tx = self.tx.clone();
        self.loader_pending = true;
        thread::spawn(move || {
            let _ = tx.send(Message::CortexLoader(
                generation,
                crate::task_manager::run_worker(|| catalog.loader(&bank).map(Box::new)),
            ));
        });
        Ok(())
    }

    pub(crate) fn apply_cortex_loader(
        &mut self,
        generation: u64,
        result: Result<Box<probex_cortex::flm::Loader>, String>,
    ) {
        if generation != self.loader_generation {
            return;
        }
        self.loader_pending = false;
        if self.cortex.dfp_sequence.is_some() {
            return;
        }
        match result {
            Ok(loader) => {
                let ram = self
                    .cortex
                    .catalog
                    .as_ref()
                    .and_then(|catalog| catalog.devices.get(self.cortex.device))
                    .and_then(|device| device.banks.get(self.cortex.bank))
                    .and_then(|bank| bank.ram);
                self.cortex.stack = programmer::default_stack(&loader, ram);
                self.cortex.loader = Some(*loader);
            }
            Err(error) => self.error = Some(error),
        }
    }

    pub(crate) fn load_cortex_pack(
        &mut self,
        path: &Path,
        target: Option<(&str, &str, Option<&str>)>,
    ) {
        let path = path.to_owned();
        let board = target
            .and(self.program_target.development_board())
            .filter(|board| board.allows_local_pack());
        let target = target.map(|(name, core, processor)| {
            (
                name.to_owned(),
                core.to_owned(),
                processor.map(str::to_owned),
            )
        });
        let selection = self.program_target.selection();
        self.run_async(
            Operation::PackImport,
            move || {
                let path = path.canonicalize().map_err(format_error)?;
                let catalog = Catalog::open(&path)?;
                let target = target.as_ref().map(|(name, core, processor)| {
                    (name.as_str(), core.as_str(), processor.as_deref())
                });
                let selected = pack_device(&catalog, &path, target, board)?;
                Ok::<_, String>((path, catalog, selected))
            },
            move |app, result| match result {
                Ok((path, catalog, selected)) => {
                    let select_import =
                        app.can_select_target() && app.program_target.selection() == selection;
                    if let Err(error) =
                        app.install_cortex_pack(path, catalog, selected, board, select_import)
                    {
                        app.error = Some(error);
                    }
                }
                Err(error) => app.error = Some(error),
            },
        );
    }

    fn install_cortex_pack(
        &mut self,
        path: PathBuf,
        catalog: Catalog,
        selected: usize,
        board: Option<&'static Board>,
        select_import: bool,
    ) -> Result<(), String> {
        let workspace = self
            .cortex
            .catalog
            .get_or_insert_with(|| Arc::new(Catalog::bundled()));
        let start = Arc::make_mut(workspace).install(catalog);
        if let Some(catalog) = &self.cortex.catalog {
            self.gdb_target.rebuild(catalog, &self.boards, false);
            self.program_target.rebuild(catalog, &self.boards, true);
            self.rtt_target.rebuild(catalog, &self.boards, false);
        }
        if select_import {
            self.cortex.script_path.clear();
            self.cortex.dfp_override = None;
            if let Some(board) = board {
                self.program_target
                    .select_board_device(board, start + selected);
            } else {
                self.program_target.select_device(start + selected);
            }
            self.sync_target_selection(self.program_target.selection())?;
        }
        self.prefs.device_packs.retain(|saved| saved != &path);
        self.prefs.device_packs.push(path);
        self.save_prefs();
        Ok(())
    }
}

fn pack_device(
    catalog: &Catalog,
    path: &Path,
    target: Option<(&str, &str, Option<&str>)>,
    board: Option<&Board>,
) -> Result<usize, String> {
    let selected = if let Some((name, core, processor)) = target {
        let matching = if let Some(board) = board {
            catalog
                .devices
                .iter()
                .enumerate()
                .filter(|(_, device)| {
                    board.matches(device)
                        && device.core == core
                        && board.preferred_bank(device).is_some()
                })
                .max_by_key(|(_, device)| {
                    (
                        device.processor.as_deref() == processor,
                        device.name.eq_ignore_ascii_case(name),
                    )
                })
                .map(|(index, _)| index)
        } else {
            catalog.match_pack_device(name, core, processor)
        };
        matching.ok_or_else(|| {
            format!(
                "{} has no compatible Flashloader for {name} {core}",
                path.display()
            )
        })?
    } else {
        0
    };
    let device = catalog
        .devices
        .get(selected)
        .ok_or("No devices in definition")?;
    let bank = board
        .and_then(|board| board.preferred_bank(device))
        .unwrap_or(0);
    let bank = device
        .banks
        .get(bank)
        .ok_or("The selected definition has no Flashloader")?;
    catalog.loader(bank)?;
    Ok(selected)
}
