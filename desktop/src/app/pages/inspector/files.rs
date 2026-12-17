// SPDX-License-Identifier: BSD-3-Clause

use super::*;

impl App {
    pub(crate) fn load_inspector_elf(&mut self, path: PathBuf) {
        let revision = self.inspector.file_revision;
        self.inspector.elf = None;
        self.inspector.elf_path.clear();
        self.read_latest(
            Operation::InspectorElf,
            move || {
                ElfImage::load(&path)
                    .map(|elf| (path, Arc::new(elf)))
                    .map_err(format_error)
            },
            move |app, result| {
                if app.inspector.file_revision != revision {
                    return;
                }
                match result {
                    Ok((path, elf)) => {
                        app.inspector.elf_path = path.display().to_string();
                        app.inspector.elf = Some(elf);
                    }
                    Err(error) => app.error = Some(error),
                }
            },
        );
    }

    pub(crate) fn load_inspector_svd(&mut self, path: PathBuf) {
        let revision = self.inspector.file_revision;
        let selected = path.display().to_string();
        self.svd.clone_from(&selected);
        self.inspector.clear_registers();
        self.inspector.svd = None;
        self.read_latest(
            Operation::InspectorSvd,
            move || {
                SvdDevice::load(&path)
                    .map(|device| (device.summary_text(), Arc::new(device)))
                    .map_err(format_error)
            },
            move |app, result| {
                if app.inspector.file_revision != revision || app.svd != selected {
                    return;
                }
                match result {
                    Ok((summary, device)) => {
                        app.inspector.svd = Some(LoadedSvd {
                            path: selected,
                            device,
                            summary,
                        });
                    }
                    Err(error) => app.error = Some(error),
                }
            },
        );
    }
}
