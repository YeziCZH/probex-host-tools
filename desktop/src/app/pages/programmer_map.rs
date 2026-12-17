// SPDX-License-Identifier: BSD-3-Clause

use super::super::*;
use super::programmer_inspect::{ImageInspection, ImageSegmentSummary};

#[derive(Clone, Debug)]
pub(crate) struct SectorGroup {
    pub(crate) start: u32,
    pub(crate) end: u64,
    pub(crate) sector_size: u32,
    pub(crate) count: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct FlashBankGeometry {
    pub(crate) label: String,
    pub(crate) start: u32,
    pub(crate) size: u32,
    pub(crate) page_size: Option<u32>,
    pub(crate) erased_byte: Option<u8>,
    pub(crate) groups: Vec<SectorGroup>,
}

impl FlashBankGeometry {
    pub(crate) fn end(&self) -> u64 {
        u64::from(self.start) + u64::from(self.size)
    }

    pub(crate) fn from_flm(
        label: impl Into<String>,
        start: u32,
        size: u32,
        loader: &probex_cortex::flm::Loader,
    ) -> Self {
        let groups = build_sector_groups(start, size, &loader.regions);
        Self {
            label: label.into(),
            start,
            size,
            page_size: Some(loader.page),
            erased_byte: Some(loader.erased),
            groups,
        }
    }

    pub(crate) fn from_dfp_sequence(region: &probex_cortex::catalog::DfpFlashRegion) -> Self {
        Self {
            label: region.name.clone(),
            start: region.region.start,
            size: region.region.size,
            page_size: Some(region.page_size),
            erased_byte: None,
            groups: Vec::new(),
        }
    }

    pub(crate) fn from_code_flash(profile: RiscvCodeFlash) -> Self {
        let (capacity, sector, _) = profile.geometry();
        let groups = if sector > 0 && capacity >= sector {
            vec![SectorGroup {
                start: RiscvCodeFlash::BASE,
                end: u64::from(RiscvCodeFlash::BASE) + u64::from(capacity),
                sector_size: sector,
                count: capacity / sector,
            }]
        } else {
            Vec::new()
        };
        Self {
            label: profile.name().to_owned(),
            start: RiscvCodeFlash::BASE,
            size: capacity,
            page_size: None,
            erased_byte: Some(0xff),
            groups,
        }
    }

    pub(crate) fn from_hpm_bank(bank: &probex_targets::xpi::FlashBank, size: u32) -> Self {
        let sector = 4096u32;
        let groups = if size >= sector {
            vec![SectorGroup {
                start: bank.config.flash_base,
                end: u64::from(bank.config.flash_base) + u64::from(size),
                sector_size: sector,
                count: size / sector,
            }]
        } else {
            Vec::new()
        };
        Self {
            label: bank.name.to_ascii_uppercase(),
            start: bank.config.flash_base,
            size,
            page_size: Some(256),
            erased_byte: Some(0xff),
            groups,
        }
    }

    pub(crate) fn contains_segment(&self, seg: &ImageSegmentSummary) -> bool {
        u64::from(seg.start) >= u64::from(self.start) && seg.end() <= self.end()
    }

    pub(crate) fn covered_bytes(&self, inspection: &ImageInspection) -> u64 {
        let bank_start = u64::from(self.start);
        let bank_end = self.end();
        inspection
            .segments
            .iter()
            .map(|seg| {
                let s = u64::from(seg.start).max(bank_start);
                let e = seg.end().min(bank_end);
                e.saturating_sub(s)
            })
            .sum()
    }

    pub(crate) fn out_of_range_bytes(&self, inspection: &ImageInspection) -> u64 {
        inspection
            .total_bytes
            .saturating_sub(self.covered_bytes(inspection))
    }
}

pub(crate) fn build_sector_groups(
    bank_start: u32,
    bank_size: u32,
    regions: &[(u32, u32)],
) -> Vec<SectorGroup> {
    if bank_size == 0 || regions.is_empty() {
        return Vec::new();
    }
    let bank_end = u64::from(bank_start) + u64::from(bank_size);
    let mut sorted: Vec<(u32, u32)> = regions
        .iter()
        .copied()
        .filter(|&(offset, sector)| sector > 0 && u64::from(offset) < u64::from(bank_size))
        .collect();
    sorted.sort_by_key(|&(offset, _)| offset);
    let mut groups = Vec::with_capacity(sorted.len());
    for (idx, &(offset, sector_size)) in sorted.iter().enumerate() {
        let start = u64::from(bank_start) + u64::from(offset);
        let next_end = sorted.get(idx + 1).map_or(bank_end, |&(next_off, _)| {
            (u64::from(bank_start) + u64::from(next_off)).min(bank_end)
        });
        let span = next_end.saturating_sub(start);
        if span == 0 {
            continue;
        }
        let count = span.div_ceil(u64::from(sector_size)) as u32;
        if let Ok(start_u32) = u32::try_from(start) {
            groups.push(SectorGroup {
                start: start_u32,
                end: next_end,
                sector_size,
                count,
            });
        }
    }
    groups
}

pub(crate) fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 && bytes.is_multiple_of(1024 * 1024) {
        format!("{} MiB", bytes / (1024 * 1024))
    } else if bytes >= 1024 * 1024 {
        format!("{:.2} MiB", bytes as f64 / (1024. * 1024.))
    } else if bytes >= 1024 && bytes.is_multiple_of(1024) {
        format!("{} KiB", bytes / 1024)
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.)
    } else {
        format!("{bytes} B")
    }
}

pub(crate) fn format_hex32(addr: u32) -> String {
    format!("0x{addr:08X}")
}

pub(crate) fn draw_flash_memory_map(
    ui: &mut egui::Ui,
    l: Language,
    bank: &FlashBankGeometry,
    inspection: Option<&ImageInspection>,
    action_range: Option<Range>,
    sectors_open: &mut bool,
) {
    let colors = kit::SemanticPalette::from_visuals(ui.visuals());
    let muted = ui.visuals().weak_text_color();
    let bank_start = u64::from(bank.start);
    let bank_end = bank.end();
    let bank_size = u64::from(bank.size).max(1);

    // Header row: bank address window + quick metrics
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.;
        ui.label(
            egui::RichText::new(format!(
                "{} .. {}",
                format_hex32(bank.start),
                format_hex32(bank_end.saturating_sub(1).min(u64::from(u32::MAX)) as u32),
            ))
            .monospace()
            .strong(),
        );
        kit::badge(ui, &format_bytes(u64::from(bank.size)), colors.primary);
        if let Some(page) = bank.page_size {
            kit::badge(ui, &format!("{} B/{}", page, l.t("page", "页")), muted);
        }
        if let Some(erased) = bank.erased_byte {
            kit::badge(
                ui,
                &format!("{} 0x{erased:02X}", l.t("Erased", "擦除态")),
                muted,
            );
        }
        if let Some(info) = inspection {
            let covered = bank.covered_bytes(info);
            let pct = (covered as f64 / bank_size as f64 * 100.).min(100.);
            let oob = bank.out_of_range_bytes(info);
            if oob > 0 {
                kit::badge(
                    ui,
                    &format!("{} · {}", l.t("Out of bank", "超出分区"), format_bytes(oob)),
                    colors.danger,
                );
            } else if covered > 0 {
                kit::badge(
                    ui,
                    &format!("{:.1}% {}", pct, l.t("used", "占用")),
                    colors.success,
                );
            }
        }
    });

    // Visual memory map bar
    let bar_h = 18.;
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().max(40.), bar_h),
        egui::Sense::hover(),
    );
    let painter = ui.painter();
    let radius = egui::CornerRadius::same(4);
    painter.rect_filled(rect, radius, ui.visuals().faint_bg_color);

    // Draw alternating subtle bands for non-uniform sector groups
    if bank.groups.len() > 1 {
        for (idx, group) in bank.groups.iter().enumerate() {
            let t0 = (u64::from(group.start).saturating_sub(bank_start) as f32 / bank_size as f32)
                .clamp(0., 1.);
            let t1 = (group.end.saturating_sub(bank_start) as f32 / bank_size as f32).clamp(0., 1.);
            let x0 = egui::lerp(rect.left()..=rect.right(), t0);
            let x1 = egui::lerp(rect.left()..=rect.right(), t1);
            if idx % 2 == 1 {
                let band = egui::Rect::from_min_max(
                    egui::pos2(x0, rect.top() + 1.),
                    egui::pos2(x1, rect.bottom() - 1.),
                );
                painter.rect_filled(
                    band,
                    0.,
                    ui.visuals().weak_text_color().linear_multiply(0.08),
                );
            }
            if idx > 0 {
                painter.vline(
                    x0,
                    (rect.top() + 2.)..=(rect.bottom() - 2.),
                    egui::Stroke::new(1_f32, ui.visuals().window_stroke.color),
                );
            }
        }
    }

    // Draw image segment blocks inside the bank
    if let Some(info) = inspection {
        for seg in &info.segments {
            let s = u64::from(seg.start).max(bank_start);
            let e = seg.end().min(bank_end);
            if e <= s {
                continue;
            }
            let t0 = ((s - bank_start) as f32 / bank_size as f32).clamp(0., 1.);
            let t1 = ((e - bank_start) as f32 / bank_size as f32).clamp(0., 1.);
            let x0 = egui::lerp(rect.left()..=rect.right(), t0);
            let x1 = egui::lerp(rect.left()..=rect.right(), t1)
                .max(x0 + 3.)
                .min(rect.right());
            let fill = if bank.contains_segment(seg) {
                colors.primary
            } else {
                colors.warning
            };
            let seg_rect = egui::Rect::from_min_max(
                egui::pos2(x0, rect.top() + 2.),
                egui::pos2(x1, rect.bottom() - 2.),
            );
            painter.rect_filled(seg_rect, 2., fill.linear_multiply(0.85));
        }
    }

    // Draw target action range indicator along the bottom edge
    if let Some(range) = action_range {
        let s = u64::from(range.start).max(bank_start);
        let e = range.end().min(bank_end);
        if e > s {
            let t0 = ((s - bank_start) as f32 / bank_size as f32).clamp(0., 1.);
            let t1 = ((e - bank_start) as f32 / bank_size as f32).clamp(0., 1.);
            let x0 = egui::lerp(rect.left()..=rect.right(), t0);
            let x1 = egui::lerp(rect.left()..=rect.right(), t1)
                .max(x0 + 3.)
                .min(rect.right());
            painter.line_segment(
                [
                    egui::pos2(x0, rect.bottom() - 1.5),
                    egui::pos2(x1, rect.bottom() - 1.5),
                ],
                egui::Stroke::new(2.5_f32, colors.warning),
            );
        }
    }

    painter.rect_stroke(
        rect,
        radius,
        ui.visuals().window_stroke,
        egui::StrokeKind::Inside,
    );

    if response.hovered() {
        let hover = if let Some(info) = inspection {
            let covered = bank.covered_bytes(info);
            format!(
                "{} ({})\n{}: {} / {}",
                bank.label,
                format_bytes(u64::from(bank.size)),
                l.t("Image in bank", "分区内镜像"),
                format_bytes(covered),
                format_bytes(u64::from(bank.size)),
            )
        } else {
            format!("{} · {}", bank.label, format_bytes(u64::from(bank.size)))
        };
        response.on_hover_text(hover);
    }

    // Collapsible sector geometry table
    if !bank.groups.is_empty() {
        let total_sectors: u32 = bank.groups.iter().map(|g| g.count).sum();
        let summary = if bank.groups.len() == 1 {
            let g = &bank.groups[0];
            format!(
                "{} · {} × {}",
                l.t("Sector geometry", "扇区布局"),
                g.count,
                format_bytes(u64::from(g.sector_size)),
            )
        } else {
            format!(
                "{} · {} {} ({} {})",
                l.t("Sector geometry", "扇区布局"),
                bank.groups.len(),
                l.t("regions", "组"),
                total_sectors,
                l.t("sectors", "扇区"),
            )
        };
        ui.horizontal(|ui| {
            let arrow = if *sectors_open { "▾" } else { "▸" };
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new(format!("{arrow} {summary}"))
                            .small()
                            .color(ui.visuals().weak_text_color()),
                    )
                    .frame(false),
                )
                .clicked()
            {
                *sectors_open = !*sectors_open;
            }
        });
        if *sectors_open {
            egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .stroke(ui.visuals().window_stroke)
                .corner_radius(egui::CornerRadius::same(kit::RADIUS_SM))
                .inner_margin(egui::Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::Grid::new("programmer-sector-geometry")
                        .num_columns(3)
                        .spacing([12., 3.])
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(l.t("Address range", "地址范围"))
                                    .small()
                                    .weak(),
                            );
                            ui.label(
                                egui::RichText::new(l.t("Layout", "扇区规格"))
                                    .small()
                                    .weak(),
                            );
                            ui.label(
                                egui::RichText::new(l.t("Region size", "区间大小"))
                                    .small()
                                    .weak(),
                            );
                            ui.end_row();
                            for group in &bank.groups {
                                let end_inclusive =
                                    group.end.saturating_sub(1).min(u64::from(u32::MAX)) as u32;
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{}..{}",
                                        format_hex32(group.start),
                                        format_hex32(end_inclusive),
                                    ))
                                    .monospace()
                                    .small(),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} × {}",
                                        group.count,
                                        format_bytes(u64::from(group.sector_size)),
                                    ))
                                    .small(),
                                );
                                ui.label(
                                    egui::RichText::new(format_bytes(
                                        group.end.saturating_sub(u64::from(group.start)),
                                    ))
                                    .small()
                                    .weak(),
                                );
                                ui.end_row();
                            }
                        });
                });
        }
    }
}

/// Renders inspected image metrics and segment table.
/// Returns `Some((start, size))` if the user clicks a segment to load its range into target actions.
pub(crate) fn draw_image_inspection(
    ui: &mut egui::Ui,
    l: Language,
    inspecting: bool,
    inspection: Option<&Result<ImageInspection, String>>,
    bank: Option<&FlashBankGeometry>,
) -> Option<(u32, u32)> {
    let colors = kit::SemanticPalette::from_visuals(ui.visuals());
    let muted = ui.visuals().weak_text_color();
    if inspecting {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(
                egui::RichText::new(l.t("Inspecting image…", "正在解析镜像…"))
                    .small()
                    .weak(),
            );
        });
        return None;
    }
    let result = inspection?;
    let info = match result {
        Ok(info) => info,
        Err(err) => {
            ui.horizontal_wrapped(|ui| {
                kit::badge(ui, l.t("Image error", "镜像异常"), colors.danger);
                ui.add(
                    egui::Label::new(egui::RichText::new(err).small().color(colors.danger)).wrap(),
                );
            });
            return None;
        }
    };

    // Compact metric strip
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        kit::badge(ui, info.format.label(), colors.primary);
        kit::badge(
            ui,
            &format!(
                "{} ({} B)",
                format_bytes(info.total_bytes),
                info.total_bytes
            ),
            muted,
        );
        kit::badge(
            ui,
            &format!("{} {}", info.segments.len(), l.t("seg", "段")),
            muted,
        );
        kit::badge(ui, &format!("CRC32 {:08X}", info.crc32), muted);
    });

    if info.segments.is_empty() {
        ui.label(
            egui::RichText::new(l.t(
                "Image contains no loadable segments.",
                "镜像不包含可烧录段。",
            ))
            .small()
            .color(colors.warning),
        );
        return None;
    }

    let mut picked_range = None;
    let shown = info.segments.len().min(6);
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(ui.visuals().window_stroke)
        .corner_radius(egui::CornerRadius::same(kit::RADIUS_SM))
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::Grid::new("programmer-image-segments")
                .num_columns(4)
                .spacing([10., 3.])
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(l.t("Segment", "段")).small().weak());
                    ui.label(
                        egui::RichText::new(l.t("Address range", "地址范围"))
                            .small()
                            .weak(),
                    );
                    ui.label(egui::RichText::new(l.t("Size", "大小")).small().weak());
                    ui.label(egui::RichText::new(l.t("Fit", "匹配")).small().weak());
                    ui.end_row();
                    for (idx, seg) in info.segments.iter().take(shown).enumerate() {
                        let end = seg.end().saturating_sub(1).min(u64::from(u32::MAX)) as u32;
                        ui.label(
                            egui::RichText::new(format!("#{idx}"))
                                .monospace()
                                .small()
                                .weak(),
                        );
                        let range_text =
                            format!("{}..{}", format_hex32(seg.start), format_hex32(end));
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(range_text).monospace().small(),
                                )
                                .frame(false),
                            )
                            .on_hover_text(l.t(
                                "Click to fill this segment into Erase / Readback range",
                                "点击将此段填入擦除/回读地址范围",
                            ))
                            .clicked()
                        {
                            picked_range = Some((seg.start, seg.size));
                        }
                        ui.label(egui::RichText::new(format_bytes(u64::from(seg.size))).small());
                        match bank {
                            Some(b) if b.contains_segment(seg) => {
                                ui.label(
                                    egui::RichText::new(l.t("OK", "匹配"))
                                        .small()
                                        .color(colors.success),
                                );
                            }
                            Some(_) => {
                                ui.label(
                                    egui::RichText::new(l.t("Out", "越界"))
                                        .small()
                                        .color(colors.danger),
                                );
                            }
                            None => {
                                ui.label(egui::RichText::new("—").small().weak());
                            }
                        }
                        ui.end_row();
                    }
                });
            if info.segments.len() > shown {
                ui.label(
                    egui::RichText::new(format!(
                        "+{} {}",
                        info.segments.len() - shown,
                        l.t("more segments", "个更多段")
                    ))
                    .small()
                    .weak(),
                );
            }
        });
    picked_range
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_non_uniform_sector_groups() {
        let groups = build_sector_groups(
            0x0800_0000,
            512 * 1024,
            &[
                (0, 16 * 1024),
                (64 * 1024, 64 * 1024),
                (128 * 1024, 128 * 1024),
            ],
        );
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].count, 4);
        assert_eq!(groups[0].sector_size, 16 * 1024);
        assert_eq!(groups[1].count, 1);
        assert_eq!(groups[1].sector_size, 64 * 1024);
        assert_eq!(groups[2].count, 3);
        assert_eq!(groups[2].sector_size, 128 * 1024);
    }
}
