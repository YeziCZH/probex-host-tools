// SPDX-License-Identifier: BSD-3-Clause

use super::*;

impl State {
    pub(crate) fn workspace(&self) -> Workspace {
        Workspace {
            elf: self.elf_path.clone(),
            start: self.start.clone(),
            length: self.length.clone(),
            link: Some(self.link),
            clock: Some(self.clock),
        }
    }

    pub(crate) fn restore_workspace(&mut self, workspace: Workspace) {
        if !workspace.start.trim().is_empty() {
            self.start = workspace.start;
        }
        if !workspace.length.trim().is_empty() {
            self.length = workspace.length;
        }
        if let Some(link) = workspace.link.filter(|link| {
            self.profile
                .as_ref()
                .is_none_or(|profile| profile.links.contains(link))
        }) {
            self.link = link;
        }
        if let Some(clock) = workspace
            .clock
            .filter(|&clock| self.link.is_wch() || clock != 0)
        {
            self.clock = clock;
        }
        if let Some(path) = workspace.elf {
            self.load_elf(path);
        }
    }

    pub(crate) fn load_elf(&mut self, path: std::path::PathBuf) {
        if self.active() || self.aux.is_some() {
            return;
        }
        self.elf_path = Some(path.clone());
        self.elf = None;
        self.run_aux(
            move || ElfControlBlock::load(path),
            |state, result| match result {
                Ok(elf) => {
                    if state.profile.is_none() {
                        state.set_architecture(elf.arm);
                    }
                    state.elf = Some(elf);
                    state.address = None;
                    state.status.clear();
                }
                Err(error) => {
                    state.elf_path = None;
                    state.status = error;
                }
            },
        );
    }

    pub(super) fn specify_address(&mut self) {
        self.address = Some(
            self.elf
                .take()
                .map_or_else(String::new, |elf| format!("{:#010x}", elf.address)),
        );
        self.elf_path = None;
        self.aux = None;
        self.status.clear();
    }

    pub(super) fn location_ready(&self) -> bool {
        self.address.is_some() || self.elf_path.is_none() || self.elf.is_some()
    }

    pub(super) fn set_architecture(&mut self, arm: bool) {
        if arm != self.link.is_arm() {
            self.link = if arm { ARM_LINKS[0] } else { RISCV_LINKS[0] };
            self.core = 0;
            self.start = if arm { "0x20000000" } else { "0x00200000" }.into();
        }
    }

    pub(super) fn elf_matches(&self) -> bool {
        self.elf
            .as_ref()
            .is_none_or(|elf| elf.arm == self.link.is_arm())
    }
}
