// SPDX-License-Identifier: BSD-3-Clause

use super::super::inspector_backend::changed_bytes;
use super::*;

fn symbol_range(elf: &ElfImage, symbol: &str, length: u32) -> Result<Range, String> {
    let input = symbol.trim();
    let addr = elf
        .resolve_variable(input)
        .ok()
        .map(|variable| variable.address)
        .or_else(|| {
            elf.list_symbols(Some(input), 50)
                .into_iter()
                .find(|s| s.name == input)
                .map(|s| s.address)
        })
        .ok_or("Symbol not found")?;
    Range::new(u32::try_from(addr).map_err(format_error)?, length)
}

impl App {
    fn request_memory_read(&mut self) {
        let address = self.inspector.address.clone();
        let length = self.inspector.length.clamp(1, MEMORY_LIMIT);
        if let Ok(base) = number(address.trim()) {
            self.read_resolved(Range::new(base, length));
            return;
        }
        let Some(elf) = self.inspector.elf.clone() else {
            self.error = Some(
                self.prefs
                    .language
                    .t(
                        "Enter a hexadecimal address or load its ELF",
                        "请输入十六进制地址或载入 ELF 文件。",
                    )
                    .into(),
            );
            return;
        };
        let revision = self.inspector.revision;
        let route = self.inspector_route();
        let query = address.clone();
        let source = Arc::clone(&elf);
        self.run_async(
            Operation::InspectorSymbol,
            move || symbol_range(&elf, &query, length),
            move |app, result| {
                if app.inspector.revision == revision
                    && app.inspector_route() == route
                    && app.inspector.address == address
                    && app.inspector.length == length
                    && app
                        .inspector
                        .elf
                        .as_ref()
                        .is_some_and(|current| Arc::ptr_eq(current, &source))
                {
                    app.read_resolved(result);
                }
            },
        );
    }

    fn read_resolved(&mut self, result: Result<Range, String>) {
        match result {
            Ok(range) => self.inspect_request(Inspect::Memory(range)),
            Err(error) => self.error = Some(error),
        }
    }

    pub(super) fn hex_panel(&mut self, ui: &mut egui::Ui) {
        let l = self.prefs.language;
        if self.inspector.length == 0 {
            self.inspector.length = 1024;
        }
        if self.inspector.group == 0 {
            self.inspector.group = 1;
        }
        let mut read = false;
        let mut elf = None;
        let mut export = None;
        let mut inspect_word = None;
        let idle = self.inspector_idle();
        let may_write = self.inspector_may_write();
        ui.horizontal_wrapped(|ui| {
            ui.add(
                kit::input(&mut self.inspector.address, 160.)
                    .hint_text(l.t("Address or ELF symbol", "地址或 ELF 符号")),
            );
            ui.add(
                egui::DragValue::new(&mut self.inspector.length)
                    .range(1..=MEMORY_LIMIT)
                    .suffix(" B"),
            );
            for (label, direction) in [("‹", false), ("›", true)] {
                if ui
                    .add_enabled(
                        idle && !self.inspector.data.is_empty(),
                        egui::Button::new(label),
                    )
                    .clicked()
                {
                    let step = self.inspector.length;
                    let next = if direction {
                        self.inspector.base.saturating_add(step)
                    } else {
                        self.inspector.base.saturating_sub(step)
                    };
                    self.inspector.address = format!("{next:#010x}");
                    read = true;
                }
            }
            read |= kit::primary_enabled(ui, idle, l.t("Read", "读取")).clicked();
            if ui.button(l.t("Open ELF…", "打开 ELF…")).clicked() {
                elf = rfd::FileDialog::new()
                    .add_filter("ELF", &["elf", "axf"])
                    .pick_file();
            }
            if self.async_ops.in_flight(Operation::InspectorSymbol)
                || self.async_ops.in_flight(Operation::InspectorElf)
            {
                ui.spinner();
            }
            if !self.inspector.elf_path.is_empty() {
                ui.weak(
                    Path::new(&self.inspector.elf_path)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy(),
                );
            }
        });
        ui.horizontal_wrapped(|ui| {
            kit::segmented(
                ui,
                &mut self.inspector.group,
                &[(1, "8-bit"), (2, "16-bit"), (4, "32-bit")],
            );
            if ui
                .add_enabled(
                    may_write
                        && self.inspector.base.is_multiple_of(4)
                        && self.inspector.data.len() >= 4,
                    egui::Button::new(l.t("Write word…", "写入字…")),
                )
                .clicked()
            {
                inspect_word = Some(self.inspector.base);
            }
            if ui
                .add_enabled(
                    !self.inspector.data.is_empty()
                        && !self.async_ops.in_flight(Operation::InspectorExport),
                    egui::Button::new(l.t("Export…", "导出…")),
                )
                .clicked()
            {
                export = rfd::FileDialog::new()
                    .add_filter("Memory", &["bin", "hex"])
                    .set_file_name("memory.bin")
                    .save_file();
            }
        });
        let (base, group, bytes, old) = (
            self.inspector.base,
            self.inspector.group,
            &self.inspector.data,
            &self.inspector.previous,
        );
        let changes = changed_bytes(old, bytes);
        let warning = kit::SemanticPalette::from_visuals(ui.visuals())
            .warning
            .gamma_multiply(0.23);
        let palette = HexStyle::new(ui, group, warning);
        egui::ScrollArea::vertical()
            .id_salt("hex-rows")
            .max_height(440.)
            .show_rows(ui, palette.height, bytes.len().div_ceil(16), |ui, rows| {
                for index in rows {
                    let offset = index * 16;
                    let data = &bytes[offset..(offset + 16).min(bytes.len())];
                    let row = HexRow {
                        address: base + offset as u32,
                        offset,
                        data,
                        old,
                        changes: &changes,
                    };
                    if let Some(address) = palette.show_row(ui, row, may_write) {
                        inspect_word = Some(address & !3);
                    }
                }
            });
        if let Some(address) = inspect_word {
            if let Some(offset) = address.checked_sub(base) {
                if let Some(data) = bytes.get(offset as usize..offset as usize + 4) {
                    self.inspector.word_address = Some(address);
                    self.inspector.word = format!("{:#010x}", value_from(data));
                }
            }
        }
        self.word_editor(ui);
        if let Some(path) = elf {
            self.load_inspector_elf(path);
        }
        if read {
            self.request_memory_read();
        }
        if let Some(path) = export {
            let bytes = self.inspector.data.clone();
            self.run_async(
                Operation::InspectorExport,
                move || export_memory(&path, base, &bytes),
                |app, result| {
                    if let Err(error) = result {
                        app.error = Some(error);
                    }
                },
            );
        }
    }

    fn word_editor(&mut self, ui: &mut egui::Ui) {
        let Some(address) = self.inspector.word_address else {
            return;
        };
        let l = self.prefs.language;
        let allow = self.inspector_may_write();
        ui.horizontal_wrapped(|ui| {
            ui.monospace(format!("{address:#010x}"));
            ui.add(kit::input(&mut self.inspector.word, 108.));
            if ui
                .add_enabled(allow, egui::Button::new(l.t("Review write…", "复核写入…")))
                .clicked()
            {
                match number(&self.inspector.word) {
                    Ok(new) => {
                        let start = (address - self.inspector.base) as usize;
                        let old = value_from(&self.inspector.data[start..start + 4]);
                        self.inspector.confirm = Some((
                            self.inspector.revision,
                            WritePlan::Word { address, old, new },
                        ));
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            if ui.button(l.t("Cancel", "取消")).clicked() {
                self.inspector.word_address = None;
            }
        });
    }
}

struct HexRow<'a> {
    address: u32,
    offset: usize,
    data: &'a [u8],
    old: &'a [u8],
    changes: &'a [usize],
}

impl HexRow<'_> {
    fn changed(&self, start: usize, len: usize) -> bool {
        let start = self.offset + start;
        let index = self.changes.partition_point(|&at| at < start);
        self.changes.get(index).is_some_and(|&at| at < start + len)
    }
}

struct HexStyle {
    group: usize,
    plain: egui::TextFormat,
    highlight: egui::TextFormat,
    char_width: f32,
    height: f32,
}

impl HexStyle {
    fn new(ui: &egui::Ui, group: usize, warning: Color32) -> Self {
        let font_id = egui::TextStyle::Monospace.resolve(ui.style());
        let char_width = ui.fonts(|fonts| fonts.glyph_width(&font_id, '0'));
        let plain = egui::TextFormat {
            font_id,
            color: ui.visuals().text_color(),
            ..Default::default()
        };
        let highlight = egui::TextFormat {
            background: warning,
            ..plain.clone()
        };
        Self {
            group,
            plain,
            highlight,
            char_width,
            height: ui.text_style_height(&egui::TextStyle::Monospace),
        }
    }

    fn show_row(&self, ui: &mut egui::Ui, row: HexRow<'_>, may_write: bool) -> Option<u32> {
        let mut job = egui::text::LayoutJob::default();
        job.append(&format!("{:08X}  ", row.address), 0., self.plain.clone());
        let cell_chars = self.group * 2 + 1;
        for (column, cell) in row.data.chunks(self.group).enumerate() {
            let format = if row.changed(column * self.group, cell.len()) {
                &self.highlight
            } else {
                &self.plain
            };
            job.append(
                &format!("{:0width$X} ", value_from(cell), width = cell_chars - 1),
                0.,
                format.clone(),
            );
        }
        let missing = (16 / self.group) - row.data.len().div_ceil(self.group);
        let mut ascii = " ".repeat(missing * cell_chars + 2);
        ascii.extend(row.data.iter().map(|byte| {
            if byte.is_ascii_graphic() || *byte == b' ' {
                char::from(*byte)
            } else {
                '.'
            }
        }));
        job.append(&ascii, 0., self.plain.clone());

        let response = ui.add(egui::Label::new(job).truncate().sense(egui::Sense::click()));
        let pos = response
            .hover_pos()
            .or_else(|| response.interact_pointer_pos())?;
        let character = ((pos.x - response.rect.left()) / self.char_width)
            .floor()
            .max(0.) as usize;
        let column = character.checked_sub(10)? / cell_chars;
        let start = column * self.group;
        if start >= row.data.len() {
            return None;
        }
        let end = (start + self.group).min(row.data.len());
        let edit = (may_write && response.double_clicked()).then_some(row.address + start as u32);
        if row.changed(start, end - start) {
            if let Some(old) = row.old.get(row.offset + start..row.offset + end) {
                response.on_hover_text(format!(
                    "{:X} → {:X}",
                    value_from(old),
                    value_from(&row.data[start..end])
                ));
            }
        }
        edit
    }
}

fn export_memory(path: &Path, base: u32, bytes: &[u8]) -> Result<(), String> {
    if path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("hex"))
    {
        use ihex::Record;
        let mut records = Vec::new();
        let mut upper = None;
        let mut offset = 0;
        while offset < bytes.len() {
            let address = base + offset as u32;
            let high = (address >> 16) as u16;
            if upper.replace(high) != Some(high) {
                records.push(Record::ExtendedLinearAddress(high));
            }
            let low = address as u16;
            let length = (bytes.len() - offset).min(16).min(65536 - usize::from(low));
            records.push(Record::Data {
                offset: low,
                value: bytes[offset..offset + length].to_vec(),
            });
            offset += length;
        }
        records.push(Record::EndOfFile);
        let output = ihex::create_object_file_representation(&records).map_err(format_error)?;
        std::fs::write(path, output).map_err(format_error)
    } else {
        std::fs::write(path, bytes).map_err(format_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon_control::DaemonSession;

    #[test]
    fn virtual_hex_scroll_renders_one_kibibyte_snapshot() {
        let ctx = egui::Context::default();
        let mut app = App::with_daemon(
            &ctx,
            Preferences::default(),
            DaemonSession::for_test(probex_runtime::RuntimeClient::with_responder(|_, _| {
                IpcResponse::Probes { probes: vec![] }
            })),
            None,
        );
        app.inspector.base = 0x8000_0000;
        app.inspector.data = (0..1024).map(|index| (index % 240) as u8).collect();
        app.inspector.previous = vec![0; 1024];
        let mut elapsed = Vec::new();
        for index in 0..31 {
            let started = Instant::now();
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1140., 650.),
                    )),
                    events: vec![
                        egui::Event::PointerMoved(egui::pos2(400., 180.)),
                        egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Point,
                            delta: egui::vec2(0., if index < 16 { -55. } else { 55. }),
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.hex_panel(ui));
                },
            );
            if index != 0 {
                elapsed.push(started.elapsed());
            }
        }
        elapsed.sort_unstable();
        eprintln!(
            "Hex 1 KiB scroll · median {:?} · p95 {:?}",
            elapsed[15], elapsed[28]
        );
        if std::env::var_os("PROBEX_PERF_STRICT").is_some() {
            assert!(
                elapsed[28] < Duration::from_millis(2),
                "Hex 1 KiB scroll p95 {:?} exceeded 2 ms budget",
                elapsed[28]
            );
        }
    }
}
