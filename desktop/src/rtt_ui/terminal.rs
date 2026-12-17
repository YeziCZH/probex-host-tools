// SPDX-License-Identifier: BSD-3-Clause

use super::console::{line_ending, LineEnding};
use crate::{app::Language, ui_kit as kit};
use eframe::egui;

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct CommandMacro {
    label: String,
    text: String,
    hex: bool,
    ending: LineEnding,
}

impl CommandMacro {
    fn payload(&self) -> Result<Vec<u8>, String> {
        if self.hex {
            parse_hex_payload(&self.text)
        } else {
            let mut bytes = self.text.as_bytes().to_vec();
            bytes.extend_from_slice(self.ending.bytes());
            Ok(bytes)
        }
    }
}

pub(crate) fn parse_hex_payload(input: &str) -> Result<Vec<u8>, String> {
    let hex: Vec<_> = input
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    if hex.is_empty() || hex.len() % 2 != 0 {
        return Err("Enter complete hexadecimal bytes, for example AA 55 01 0D".into());
    }
    let mut result = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_chunks::<2>().0 {
        let high = char::from(pair[0]).to_digit(16);
        let low = char::from(pair[1]).to_digit(16);
        let value = high
            .zip(low)
            .ok_or("Hexadecimal bytes may contain only 0–9 and A–F")?;
        result.push((value.0 * 16 + value.1) as u8);
    }
    Ok(result)
}

#[derive(Default)]
pub(crate) struct MacroAction {
    pub(crate) changed: bool,
    pub(crate) send: Option<Result<Vec<u8>, String>>,
}

pub(crate) fn macros(
    ui: &mut egui::Ui,
    macros: &mut Vec<CommandMacro>,
    l: Language,
    can_send: bool,
) -> MacroAction {
    let mut action = MacroAction::default();
    let mut remove = None;
    ui.horizontal_wrapped(|ui| {
        let popup = ui.menu_button(l.t("Commands", "快捷命令"), |ui| {
            let id = egui::Id::new("console-command-draft");
            let mut draft = ui
                .ctx()
                .data(|data| data.get_temp::<CommandMacro>(id))
                .unwrap_or_default();
            ui.add(
                kit::input(&mut draft.label, 110.)
                    .hint_text(l.t("Name", "名称"))
                    .char_limit(40),
            );
            ui.add(
                kit::input(&mut draft.text, 190.)
                    .hint_text(l.t("Command or bytes", "命令或字节"))
                    .char_limit(4096),
            );
            ui.horizontal(|ui| {
                ui.checkbox(&mut draft.hex, l.t("Hex bytes", "十六进制"));
                if !draft.hex {
                    line_ending(ui, "macro-ending", &mut draft.ending);
                }
                if ui
                    .add_enabled(
                        macros.len() < 12
                            && !draft.label.trim().is_empty()
                            && !draft.text.is_empty(),
                        egui::Button::new(l.t("Add", "添加")),
                    )
                    .clicked()
                {
                    match draft.payload() {
                        Ok(_) => {
                            macros.push(std::mem::take(&mut draft));
                            action.changed = true;
                        }
                        Err(error) => action.send = Some(Err(error)),
                    }
                }
            });
            for (index, command) in macros.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(&command.label);
                    if ui
                        .small_button("×")
                        .on_hover_text(l.t("Remove command", "删除命令"))
                        .clicked()
                    {
                        remove = Some(index);
                    }
                });
            }
            ui.ctx().data_mut(|data| data.insert_temp(id, draft));
        });
        popup.response.on_hover_text(l.t(
            "Add, remove or send up to 12 commands",
            "最多添加、删除或发送 12 条命令",
        ));
        for command in macros.iter() {
            if ui
                .add_enabled(
                    can_send,
                    egui::Button::new(&command.label).corner_radius(12.),
                )
                .clicked()
            {
                action.send = Some(command.payload());
            }
        }
    });
    if let Some(index) = remove {
        macros.remove(index);
        action.changed = true;
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_and_search_follow_rows_until_evicted_or_cleared() {
        use super::super::buffer::ROW_LIMIT;
        let mut buffer = RttBuffer::default();
        let mut filter = LineFilter::default();
        buffer.push_bytes(b"match 1\nmatch 2\nmatch 3\n");
        buffer.push_bytes(&vec![b'\n'; ROW_LIMIT - 4]);
        filter.update(&buffer, "match");
        filter.selection = Some((1, 2));
        filter.current = Some(1);
        buffer.push_bytes(b"\n");
        filter.update(&buffer, "match");
        assert_eq!(filter.current, Some(0));
        assert_eq!(filter.copy_selection(&buffer), "match 2\nmatch 3");
        buffer.push_bytes(b"\n");
        filter.update(&buffer, "match");
        assert_eq!(filter.current, None);
        assert_eq!(filter.selection, None);

        for ansi in [true, false] {
            filter.selection = Some((0, 0));
            filter.current = Some(0);
            if ansi {
                buffer.push_bytes(b"\x1b[2J");
            } else {
                buffer.clear();
            }
            buffer.push_bytes(b"match again");
            filter.update(&buffer, "match");
            assert_eq!(filter.current, None);
            assert_eq!(filter.copy_selection(&buffer), "");
        }
    }

    #[test]
    fn hex_payload_parser_accepts_spaced_bytes_and_rejects_half_bytes() {
        assert_eq!(
            parse_hex_payload("AA 55 01\t0d").unwrap(),
            [0xaa, 0x55, 0x01, 0x0d]
        );
        assert!(parse_hex_payload("AA 5").is_err());
        assert!(parse_hex_payload("AA GG").is_err());
    }

    #[test]
    fn terminal_key_encoder_supports_termios_controls_enter_and_backspace_modes() {
        use egui::{Event, Key, Modifiers};
        let ctx = egui::Context::default();
        let encode = |modifiers, events, options| {
            let mut out = Vec::new();
            let _ = ctx.run(
                egui::RawInput {
                    modifiers,
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        out = encode_terminal_keys(ui, options);
                    });
                },
            );
            out
        };
        let press = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        assert_eq!(
            encode(
                Modifiers::NONE,
                vec![
                    press(Key::Enter, Modifiers::NONE),
                    press(Key::Backspace, Modifiers::NONE),
                    press(Key::Delete, Modifiers::NONE),
                    press(Key::Home, Modifiers::NONE),
                    press(Key::End, Modifiers::NONE),
                ],
                TerminalKeyOptions::default(),
            ),
            b"\r\x7f\x1b[3~\x1b[H\x1b[F"
        );
        assert_eq!(
            encode(
                Modifiers::NONE,
                vec![
                    press(Key::Enter, Modifiers::NONE),
                    press(Key::Backspace, Modifiers::NONE),
                ],
                TerminalKeyOptions {
                    enter: TerminalEnter::CrLf,
                    backspace: TerminalBackspace::Bs,
                    local_echo: false,
                },
            ),
            b"\r\n\x08"
        );
        assert_eq!(
            encode(
                Modifiers::CTRL,
                vec![
                    press(Key::A, Modifiers::CTRL),
                    press(Key::C, Modifiers::CTRL),
                    press(Key::D, Modifiers::CTRL),
                    press(Key::L, Modifiers::CTRL),
                    press(Key::U, Modifiers::CTRL),
                    press(Key::Z, Modifiers::CTRL),
                ],
                TerminalKeyOptions::default(),
            ),
            vec![0x01, 0x03, 0x04, 0x0c, 0x15, 0x1a]
        );
    }
}

use super::buffer::{RttBuffer, TerminalLine};

#[derive(Default)]
pub(crate) struct LineFilter {
    revision: u64,
    first_row: u64,
    query: String,
    case_insensitive: bool,
    filter_only: bool,
    matches: Vec<usize>,
    current: Option<usize>,
    selection: Option<(usize, usize)>,
}

impl LineFilter {
    fn update(&mut self, buffer: &RttBuffer, query: &str) {
        if self.revision == buffer.revision() && self.query == query {
            return;
        }
        let removed = usize::try_from(buffer.first_row() - self.first_row).unwrap_or(usize::MAX);
        self.first_row = buffer.first_row();
        self.selection = self
            .selection
            .and_then(|(a, b)| Some((a.checked_sub(removed)?, b.checked_sub(removed)?)));
        let current_row = self
            .current
            .take()
            .filter(|_| self.query == query)
            .and_then(|i| self.matches.get(i)?.checked_sub(removed));
        self.revision = buffer.revision();
        query.clone_into(&mut self.query);
        self.matches.clear();
        if query.is_empty() {
            return;
        }
        let needle = if self.case_insensitive {
            query.to_lowercase()
        } else {
            query.to_owned()
        };
        self.matches.extend(
            buffer
                .lines()
                .iter()
                .enumerate()
                .filter_map(|(index, line)| {
                    let contains = if self.case_insensitive {
                        line.text.to_lowercase().contains(&needle)
                    } else {
                        line.text.contains(&needle)
                    };
                    contains.then_some(index)
                }),
        );
        self.current = current_row.and_then(|row| self.matches.binary_search(&row).ok());
    }

    fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        buffer: &RttBuffer,
        query: &str,
        l: Language,
    ) -> Option<usize> {
        self.update(buffer, query);
        if query.is_empty() {
            return None;
        }
        let mut jump = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .checkbox(&mut self.case_insensitive, l.t("Ignore case", "忽略大小写"))
                .changed()
            {
                self.query.clear();
                self.update(buffer, query);
            }
            ui.checkbox(&mut self.filter_only, l.t("Only matches", "仅显示匹配项"));
            let count = self.matches.len();
            let previous = ui
                .add_enabled(count > 0, egui::Button::new(l.t("Previous", "上一条")))
                .clicked();
            let next = ui
                .add_enabled(count > 0, egui::Button::new(l.t("Next", "下一条")))
                .clicked();
            if previous || next {
                let index = self
                    .current
                    .map_or(if previous { count - 1 } else { 0 }, |n| {
                        if previous {
                            n.wrapping_add(count).wrapping_sub(1) % count
                        } else {
                            (n + 1) % count
                        }
                    });
                self.current = Some(index);
                jump = Some(if self.filter_only {
                    index
                } else {
                    self.matches[index]
                });
            }
            ui.weak(format!(
                "{}/{count}",
                self.current.filter(|&i| i < count).map_or(0, |i| i + 1)
            ));
        });
        jump
    }

    fn copy_matching(&self, buffer: &RttBuffer) -> String {
        self.matches
            .iter()
            .filter_map(|&index| buffer.lines().get(index))
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn copy_selection(&self, buffer: &RttBuffer) -> String {
        let Some((a, b)) = self.selection else {
            return String::new();
        };
        buffer
            .lines()
            .iter()
            .skip(a.min(b))
            .take(a.abs_diff(b) + 1)
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub(crate) struct LogDisplay<'a> {
    pub id: &'a str,
    pub height: f32,
    pub timestamps: bool,
    pub hex: bool,
    pub auto_scroll: bool,
    pub empty: &'a str,
    pub language: Language,
}

const ANSI: [[u8; 3]; 16] = [
    [131, 145, 165],
    [243, 119, 122],
    [125, 210, 149],
    [231, 186, 98],
    [130, 172, 253],
    [225, 150, 238],
    [116, 205, 218],
    [217, 222, 232],
    [165, 180, 196],
    [255, 156, 166],
    [163, 239, 183],
    [255, 222, 142],
    [164, 201, 255],
    [246, 182, 247],
    [163, 231, 240],
    [253, 255, 255],
];

fn line_label(line: &TerminalLine, ui: &egui::Ui, timestamps: bool) -> egui::Label {
    let prefix = timestamps.then(|| format!("[{:>8} ms] ", line.time_ms));
    if line.spans.is_empty() {
        let text = prefix.map_or_else(
            || std::borrow::Cow::Borrowed(line.text.as_str()),
            |prefix| std::borrow::Cow::Owned(prefix + &line.text),
        );
        return egui::Label::new(egui::RichText::new(text.as_ref()).monospace()).truncate();
    }
    let default = egui::TextFormat {
        font_id: egui::TextStyle::Monospace.resolve(ui.style()),
        color: ui.visuals().text_color(),
        ..Default::default()
    };
    let mut job = egui::text::LayoutJob::default();
    if let Some(prefix) = prefix {
        job.append(&prefix, 0., default.clone());
    }
    let mut start = 0;
    for span in &line.spans {
        if start < span.range.start {
            job.append(&line.text[start..span.range.start], 0., default.clone());
        }
        let mut format = default.clone();
        if let Some(color) = span.style.color {
            let index = if span.style.bold { color | 8 } else { color };
            let [r, g, b] = ANSI[usize::from(index)];
            format.color = egui::Color32::from_rgb(r, g, b);
        }
        if span.style.bold {
            format.extra_letter_spacing = 0.35;
        }
        job.append(&line.text[span.range.clone()], 0., format);
        start = span.range.end;
    }
    job.append(&line.text[start..], 0., default);
    egui::Label::new(job).truncate()
}

pub(crate) fn render_log(
    ui: &mut egui::Ui,
    buffer: &RttBuffer,
    filter: &mut LineFilter,
    query: &str,
    display: LogDisplay<'_>,
) -> egui::Rect {
    let jump = if display.hex {
        None
    } else {
        filter.toolbar(ui, buffer, query, display.language)
    };
    let filtered = !display.hex && !query.is_empty() && filter.filter_only;
    let count = if display.hex {
        buffer.hex_len()
    } else if filtered {
        filter.matches.len()
    } else {
        buffer.lines().len()
    };
    egui::Frame::new()
        .fill(egui::Color32::from_rgb(21, 32, 49))
        .corner_radius(6.)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.visuals_mut().override_text_color = Some(egui::Color32::from_rgb(223, 233, 247));
            let mut scroll = egui::ScrollArea::vertical()
                .id_salt(display.id)
                .max_height(display.height)
                .min_scrolled_height(display.height)
                .auto_shrink([false, false])
                .stick_to_bottom(
                    display.auto_scroll
                        && jump.is_none()
                        && (display.hex || filter.current.is_none()),
                );
            let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
            if let Some(row) = jump {
                scroll = scroll.vertical_scroll_offset(
                    row_height.mul_add(row as f32, row as f32 * ui.spacing().item_spacing.y),
                );
            }
            if count == 0 {
                return scroll.show(ui, |ui| ui.monospace(display.empty)).inner_rect;
            }
            scroll
                .show_rows(ui, row_height, count, |ui, rows| {
                    for index in rows {
                        let row = if filtered {
                            filter.matches[index]
                        } else {
                            index
                        };
                        if display.hex {
                            ui.monospace(buffer.hex_line(row));
                        } else if let Some(line) = buffer.lines().get(row) {
                            let r = ui.add(
                                line_label(line, ui, display.timestamps)
                                    .sense(egui::Sense::click()),
                            );
                            if r.clicked() {
                                let first = filter.selection.map_or(row, |selected| selected.0);
                                filter.selection =
                                    Some(if ui.input(|input| input.modifiers.shift) {
                                        (first, row)
                                    } else {
                                        (row, row)
                                    });
                            }
                            if filter.current.and_then(|i| filter.matches.get(i)) == Some(&row) {
                                ui.painter().rect_stroke(
                                    r.rect.expand(2.),
                                    2.,
                                    egui::Stroke::new(1_f32, egui::Color32::LIGHT_YELLOW),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            r.context_menu(|ui| {
                                let l = display.language;
                                if ui.button(l.t("Copy line", "复制此行")).clicked() {
                                    ui.ctx().copy_text(line.text.clone());
                                    ui.close();
                                }
                                if ui
                                    .add_enabled(
                                        filter.selection.is_some(),
                                        egui::Button::new(l.t("Copy selected rows", "复制选中行")),
                                    )
                                    .clicked()
                                {
                                    ui.ctx().copy_text(filter.copy_selection(buffer));
                                    ui.close();
                                }
                                if ui
                                    .add_enabled(
                                        !filter.matches.is_empty(),
                                        egui::Button::new(l.t("Copy matching rows", "复制匹配行")),
                                    )
                                    .clicked()
                                {
                                    ui.ctx().copy_text(filter.copy_matching(buffer));
                                    ui.close();
                                }
                            });
                        }
                    }
                })
                .inner_rect
        })
        .inner
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TerminalEnter {
    #[default]
    Cr,
    Lf,
    CrLf,
}

impl TerminalEnter {
    pub(crate) fn bytes(self) -> &'static [u8] {
        match self {
            Self::Cr => b"\r",
            Self::Lf => b"\n",
            Self::CrLf => b"\r\n",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Cr => "CR",
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TerminalBackspace {
    #[default]
    Del,
    Bs,
}

impl TerminalBackspace {
    pub(crate) fn bytes(self) -> &'static [u8] {
        match self {
            Self::Del => b"\x7f",
            Self::Bs => b"\x08",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Del => "DEL (0x7F)",
            Self::Bs => "BS (0x08)",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TerminalKeyOptions {
    pub(crate) enter: TerminalEnter,
    pub(crate) backspace: TerminalBackspace,
    pub(crate) local_echo: bool,
}

fn ctrl_ascii(key: egui::Key) -> Option<u8> {
    use egui::Key::*;
    Some(match key {
        A => 0x01,
        B => 0x02,
        C => 0x03,
        D => 0x04,
        E => 0x05,
        F => 0x06,
        G => 0x07,
        H => 0x08,
        I => 0x09,
        J => 0x0a,
        K => 0x0b,
        L => 0x0c,
        M => 0x0d,
        N => 0x0e,
        O => 0x0f,
        P => 0x10,
        Q => 0x11,
        R => 0x12,
        S => 0x13,
        T => 0x14,
        U => 0x15,
        V => 0x16,
        W => 0x17,
        X => 0x18,
        Y => 0x19,
        Z => 0x1a,
        _ => return None,
    })
}

pub(crate) fn encode_terminal_keys(ui: &egui::Ui, options: TerminalKeyOptions) -> Vec<u8> {
    let mut output = Vec::new();
    let (events, modifiers) = ui.input(|state| (state.events.clone(), state.modifiers));
    for event in events {
        match event {
            // egui-winit translates Ctrl+C into Copy on Windows and Linux.
            // This handler only runs for a focused terminal owning the input.
            egui::Event::Copy
                if !cfg!(target_os = "macos")
                    && modifiers.ctrl
                    && !modifiers.shift
                    && !modifiers.alt =>
            {
                output.push(3);
            }
            egui::Event::Text(text) | egui::Event::Paste(text) => {
                output.extend_from_slice(text.as_bytes());
            }
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                if modifiers.ctrl && !modifiers.alt && !modifiers.mac_cmd && !modifiers.shift {
                    if let Some(byte) = ctrl_ascii(key) {
                        output.push(byte);
                        continue;
                    }
                }
                use egui::Key::*;
                let code: &[u8] = match key {
                    Enter => options.enter.bytes(),
                    Backspace => options.backspace.bytes(),
                    Delete => b"\x1b[3~",
                    Tab => b"\t",
                    Escape => b"\x1b",
                    Home => b"\x1b[H",
                    End => b"\x1b[F",
                    PageUp => b"\x1b[5~",
                    PageDown => b"\x1b[6~",
                    ArrowUp => b"\x1b[A",
                    ArrowDown => b"\x1b[B",
                    ArrowRight => b"\x1b[C",
                    ArrowLeft => b"\x1b[D",
                    _ => b"",
                };
                output.extend_from_slice(code);
            }
            _ => {}
        }
    }
    output
}
