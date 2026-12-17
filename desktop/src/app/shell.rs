// SPDX-License-Identifier: BSD-3-Clause

use super::*;
pub(crate) use crate::shared::prefs::chrome_palette;
use kit::icons::{nav_button, Icon};

fn apply_chrome_visuals(
    ui: &mut egui::Ui,
    chrome: Color32,
    text: Color32,
    muted: Color32,
    accent: Color32,
) {
    let visuals = ui.visuals_mut();
    visuals.dark_mode = true;
    visuals.override_text_color = Some(text);
    visuals.weak_text_color = Some(muted);
    visuals.hyperlink_color = accent;
    visuals.window_fill = chrome;
    visuals.window_stroke = egui::Stroke::new(1_f32, chrome.lerp_to_gamma(text, 0.22));
    visuals.selection.bg_fill = chrome.lerp_to_gamma(text, 0.13);
    visuals.selection.stroke = egui::Stroke::NONE;
    for (widget, mix) in [
        (&mut visuals.widgets.inactive, 0.),
        (&mut visuals.widgets.hovered, 0.09),
        (&mut visuals.widgets.active, 0.16),
        (&mut visuals.widgets.open, 0.12),
    ] {
        let fill = chrome.lerp_to_gamma(text, mix);
        widget.weak_bg_fill = fill;
        widget.bg_fill = fill;
        widget.bg_stroke = egui::Stroke::NONE;
        widget.fg_stroke.color = text;
    }
}

fn toolbar_divider(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(1., 16.), egui::Sense::hover());
    ui.painter()
        .vline(rect.center().x, rect.y_range(), ui.visuals().window_stroke);
}

impl App {
    pub(crate) fn navigation(&mut self, ctx: &egui::Context, radius: u8) {
        let l = self.prefs.language;
        let compact = self.prefs.nav_collapsed || ctx.screen_rect().width() < 600.;
        let (chrome, text, muted, accent) = chrome_palette(self.prefs.theme);
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let hairline = egui::Stroke::new(1_f32, chrome.lerp_to_gamma(text, 0.14));
        egui::SidePanel::left("main-navigation")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(chrome)
                    .corner_radius(egui::CornerRadius {
                        nw: radius,
                        sw: radius,
                        ..egui::CornerRadius::ZERO
                    })
                    .inner_margin(egui::Margin {
                        left: 8,
                        right: 8,
                        top: 0,
                        bottom: 8,
                    }),
            )
            .exact_width(if compact { 48. } else { 172. })
            .resizable(false)
            .show(ctx, |ui| {
                apply_chrome_visuals(ui, chrome, text, muted, accent);
                ui.spacing_mut().item_spacing.y = 3.;
                let panel_rect = ui.max_rect();
                let full_x = (panel_rect.left() - 8.)..=(panel_rect.right() + 8.);
                ui.painter().vline(
                    panel_rect.right() + 7.5,
                    panel_rect.top()..=(panel_rect.bottom() + 8.),
                    hairline,
                );

                // Top brand header aligned pixel-for-pixel with the 41 px top command bar.
                let brand_h = kit::CONTROL_HEIGHT + 12.;
                let header_rect = ui
                    .allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), brand_h),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            let tile_size = egui::vec2(26., 26.);
                            let paint_brand_tile = |ui: &mut egui::Ui, rect: egui::Rect| {
                                ui.painter().rect_filled(
                                    rect,
                                    6.,
                                    chrome.lerp_to_gamma(accent, 0.16),
                                );
                                ui.painter().rect_stroke(
                                    rect,
                                    6.,
                                    egui::Stroke::new(1_f32, accent.linear_multiply(0.36)),
                                    egui::StrokeKind::Inside,
                                );
                                kit::draw_chip(ui, rect.center(), accent);
                            };
                            if compact {
                                ui.with_layout(
                                    egui::Layout::centered_and_justified(
                                        egui::Direction::LeftToRight,
                                    ),
                                    |ui| {
                                        let (rect, response) = ui.allocate_exact_size(
                                            tile_size,
                                            egui::Sense::click_and_drag(),
                                        );
                                        paint_brand_tile(ui, rect);
                                        if !self.prefs.use_native_decorations {
                                            kit::handle_window_drag(ui, &response, maximized);
                                        }
                                        if response
                                            .on_hover_text(l.t("Expand navigation", "展开导航"))
                                            .clicked()
                                        {
                                            self.prefs.nav_collapsed = false;
                                            self.save_prefs();
                                        }
                                    },
                                );
                            } else {
                                ui.spacing_mut().item_spacing.x = 6.;
                                let (tile_rect, tile_resp) = ui
                                    .allocate_exact_size(tile_size, egui::Sense::click_and_drag());
                                paint_brand_tile(ui, tile_rect);
                                if !self.prefs.use_native_decorations {
                                    kit::handle_window_drag(ui, &tile_resp, maximized);
                                }
                                let toggle_w = 24.;
                                let drag_w = (ui.available_width() - toggle_w - 6.).max(40.);
                                let (drag_rect, drag_resp) = ui.allocate_exact_size(
                                    egui::vec2(drag_w, brand_h),
                                    egui::Sense::click_and_drag(),
                                );
                                ui.painter().text(
                                    drag_rect.left_center() + egui::vec2(2., 0.),
                                    egui::Align2::LEFT_CENTER,
                                    "ProbeX",
                                    egui::FontId::proportional(15.5),
                                    Color32::WHITE,
                                );
                                if !self.prefs.use_native_decorations {
                                    kit::handle_window_drag(ui, &drag_resp, maximized);
                                }
                                if ui
                                    .scope(|ui| {
                                        ui.spacing_mut().button_padding = egui::vec2(4., 2.);
                                        ui.add(
                                            egui::Button::new(
                                                egui::RichText::new("«").color(muted).strong(),
                                            )
                                            .min_size(egui::vec2(toggle_w, 24.)),
                                        )
                                    })
                                    .inner
                                    .on_hover_text(l.t("Collapse navigation", "收起导航"))
                                    .clicked()
                                {
                                    self.prefs.nav_collapsed = true;
                                    self.save_prefs();
                                }
                            }
                        },
                    )
                    .response
                    .rect;
                ui.painter()
                    .hline(full_x.clone(), header_rect.bottom() - 0.5, hairline);
                ui.add_space(5.);

                let groups: &[(&str, &[Page])] = &[
                    (
                        l.t("DEBUG", "核心调试"),
                        &[Page::Debugger, Page::Programmer, Page::Gdb, Page::Rtt],
                    ),
                    (
                        l.t("OBSERVE", "观测与协同"),
                        &[Page::View, Page::Inspector, Page::MissionControl],
                    ),
                ];
                for (index, &(group, pages)) in groups.iter().enumerate() {
                    if index != 0 {
                        ui.add_space(6.);
                    }
                    if !compact {
                        ui.horizontal(|ui| {
                            ui.add_space(6.);
                            ui.label(egui::RichText::new(group).size(10.).strong().color(muted));
                        });
                    }
                    for &page in pages {
                        self.nav_item(ui, page, compact);
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    self.nav_item(ui, Page::About, compact);
                    self.nav_item(ui, Page::Help, compact);
                    self.nav_item(ui, Page::Settings, compact);
                    ui.add_space(4.);
                    let sep_y = ui.cursor().bottom() - 2.;
                    ui.painter().hline(full_x, sep_y, hairline);
                    ui.add_space(4.);
                });
            });
    }

    fn nav_item(&mut self, ui: &mut egui::Ui, page: Page, compact: bool) {
        let palette = kit::SemanticPalette::from_visuals(ui.visuals());
        let approvals =
            (!self.mission.pending_approvals.is_empty()).then(|| self.mission.approvals_allowed());
        let badge = sidebar_badge(
            page,
            self.gdb.as_ref().is_some_and(|server| !server.stopped()),
            self.rtt.connected() || self.uart.active(),
            self.direct_watch.task.is_some()
                || (self.mission.agent_online && !self.mission.view_samples.is_empty()),
            approvals,
            palette,
        );
        if nav_button(
            ui,
            page.icon(),
            page.title(self.prefs.language),
            compact,
            self.page == page,
            badge,
        )
        .clicked()
        {
            self.page = page;
        }
    }

    pub(crate) fn connection_header(&mut self, ctx: &egui::Context) {
        let l = self.prefs.language;
        let width = ctx.available_rect().width();
        let compact = width < 700.;
        let narrow = width < 820.;
        let probe_width = if compact {
            106.
        } else if narrow {
            114.
        } else if width < 960. {
            152.
        } else {
            208.
        };
        let radius = if self.prefs.use_native_decorations {
            0
        } else {
            kit::window_radius(ctx)
        };
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        egui::TopBottomPanel::top("devices")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(ctx.style().visuals.window_fill)
                    .corner_radius(egui::CornerRadius {
                        ne: radius,
                        ..egui::CornerRadius::ZERO
                    })
                    .inner_margin(egui::Margin::symmetric(12, 6)),
            )
            .show(ctx, |ui| {
                let mut selection = self.selected.clone();
                let colors = kit::SemanticPalette::from_visuals(ui.visuals());
                let inactive = self
                    .async_ops
                    .in_flight(super::async_ops::Operation::DaemonBinding);
                ui.spacing_mut().item_spacing = egui::vec2(6., 0.);
                let row = ui
                    .horizontal(|ui| {
                        ui.set_height(kit::CONTROL_HEIGHT);
                        let name = self.selected_debugger().map_or_else(
                            || l.t("Select probe", "选择探针").to_owned(),
                            |dev| format!("{} · {}", dev.label, dev.id),
                        );
                        ui.add_enabled_ui(!inactive, |ui| {
                            ComboBox::from_id_salt("device")
                                .width(probe_width)
                                .truncate()
                                .selected_text(&name)
                                .show_ui(ui, |ui| {
                                    if self.devices.is_empty() {
                                        ui.label(l.t("No USB probes found", "未找到 USB 探针"));
                                    }
                                    for device in &self.devices {
                                        ui.selectable_value(
                                            &mut selection,
                                            device.id.clone(),
                                            format!("{} · {}", device.label, device.id),
                                        );
                                    }
                                })
                                .response
                                .on_hover_text(name);
                        });
                        if ui
                            .add_enabled_ui(!inactive && !self.manual_refresh_pending(), |ui| {
                                icon_button(
                                    ui,
                                    Icon::Refresh,
                                    l.t("Refresh USB", "刷新 USB"),
                                    false,
                                )
                            })
                            .inner
                            .clicked()
                        {
                            self.refresh();
                        }
                        let (voltage, label, color) = if let Some(hardware) = &self.hardware {
                            let value = hardware.voltage.filter(|voltage| voltage.vref_valid).map(
                                |voltage| format!("{:.2} V", f32::from(voltage.vref_mv) / 1000.),
                            );
                            (value, l.t("Connected", "已连接"), colors.success)
                        } else if self.pending {
                            (None, l.t("Checking", "检测中"), colors.warning)
                        } else {
                            (
                                None,
                                l.t("Disconnected", "未连接"),
                                ui.visuals().weak_text_color(),
                            )
                        };
                        let label =
                            voltage.map_or(label.to_owned(), |voltage| format!("VTref {voltage}"));
                        ui.allocate_ui_with_layout(
                            egui::vec2(0., kit::CONTROL_HEIGHT),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| kit::badge(ui, &label, color),
                        );
                        if self.target_picker().is_some() {
                            toolbar_divider(ui);
                            self.target_header(ui);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if !self.prefs.use_native_decorations {
                                ui.scope(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.;
                                    kit::window_controls(
                                        ui,
                                        maximized,
                                        self.window_close_allowed(),
                                        [
                                            l.t("Minimize", "最小化"),
                                            if maximized {
                                                l.t("Restore", "还原")
                                            } else {
                                                l.t("Maximize or restore", "最大化或还原")
                                            },
                                            if self.window_close_allowed() {
                                                l.t("Close", "关闭")
                                            } else {
                                                l.t(
                                                    "Cancel the running operation before closing.",
                                                    "请先取消正在运行的操作，再关闭窗口。",
                                                )
                                            },
                                        ],
                                    );
                                });
                                toolbar_divider(ui);
                            }
                            if icon_button(
                                ui,
                                Icon::Dock,
                                l.t("Toggle docked console", "展开或收起停靠控制台"),
                                self.prefs.console_dock_open,
                            )
                            .clicked()
                            {
                                self.toggle_console_dock();
                            }
                            let ai_label = if narrow {
                                "AI"
                            } else if self.mission.agent_online {
                                l.t("AI online", "AI 在线")
                            } else {
                                l.t("AI standby", "AI 待命")
                            };
                            ui.menu_button(ai_label, |ui| {
                                if ui.button(l.t("AI Control", "AI 控制中心")).clicked() {
                                    self.page = Page::MissionControl;
                                    ui.close();
                                }
                                ui.checkbox(
                                    &mut self.mission.drawer_open,
                                    l.t("AI activity", "AI 活动"),
                                );
                                let mut read_only = self.mission.ai_read_only;
                                if ui
                                    .toggle_value(&mut read_only, l.t("AI read-only", "AI 只读锁"))
                                    .changed()
                                {
                                    self.set_ai_read_only(read_only);
                                }
                                let control = if self.mission.human_control {
                                    l.t("Return control to AI", "交还控制")
                                } else {
                                    l.t("Take control", "接管控制")
                                };
                                if ui.button(control).clicked() {
                                    self.toggle_human_control();
                                }
                                if ui
                                    .add(kit::danger_button(ui, l.t("Emergency stop", "紧急中止")))
                                    .clicked()
                                {
                                    self.emergency_stop();
                                    ui.close();
                                }
                            });
                            let approvals = self.mission.pending_approvals.len();
                            if approvals != 0 && self.mission.approvals_allowed() {
                                let label = approvals.to_string();
                                if ui
                                    .add(kit::warning_button(ui, &label))
                                    .on_hover_text(l.t("Pending approvals", "待审批"))
                                    .clicked()
                                {
                                    self.page = Page::MissionControl;
                                }
                            }
                            if (self.mission.tasks.is_any_probe_busy() || self.mission.agent_online)
                                && ui
                                    .add(kit::danger_button(
                                        ui,
                                        if compact {
                                            "■"
                                        } else {
                                            l.t("Stop", "急停")
                                        },
                                    ))
                                    .on_hover_text(l.t("Emergency stop", "紧急中止"))
                                    .clicked()
                            {
                                self.emergency_stop();
                            }
                            if !self.prefs.use_native_decorations {
                                let drag_w = ui.available_width().max(0.);
                                if drag_w > 4. {
                                    let (_, drag) = ui.allocate_exact_size(
                                        egui::vec2(drag_w, kit::CONTROL_HEIGHT),
                                        egui::Sense::click_and_drag(),
                                    );
                                    kit::handle_window_drag(ui, &drag, maximized);
                                }
                            }
                        });
                    })
                    .response
                    .rect;
                let full_x = (row.left() - 12.)..=(row.right() + 12.);
                ui.painter()
                    .hline(full_x, row.bottom() + 5.5, ui.visuals().window_stroke);
                self.select_probe(selection);
            });
        let blocked = self.mission.blocked_approval_count();
        if blocked > 0 {
            egui::TopBottomPanel::top("blocked-approvals").show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let message = if l == Language::Chinese {
                        format!("外部 Daemon 未核验，有 {blocked} 项审批已拦截")
                    } else {
                        let count = if blocked == 1 {
                            "approval"
                        } else {
                            "approvals"
                        };
                        format!("External daemon unverified · {blocked} {count} blocked")
                    };
                    ui.colored_label(ui.visuals().warn_fg_color, message);
                    if ui.button(l.t("Verify…", "前往核验…")).clicked() {
                        self.page = Page::MissionControl;
                        self.mission.focus_external_challenge = true;
                    }
                });
            });
        }
    }

    pub(crate) fn mission_drawer(&mut self, ctx: &egui::Context, radius: u8) {
        let l = self.prefs.language;
        let max_width = (ctx.screen_rect().width() * 0.40).clamp(240., 460.);
        egui::SidePanel::right("ai-mission-drawer")
            .frame(
                egui::Frame::side_top_panel(&ctx.style()).corner_radius(egui::CornerRadius {
                    se: radius,
                    ..egui::CornerRadius::ZERO
                }),
            )
            .resizable(true)
            .default_width(320.0_f32.min(max_width))
            .max_width(max_width)
            .show_animated(ctx, self.mission.drawer_open, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(l.t("AI activity", "AI 活动"));
                    if ui.small_button("×").clicked() {
                        self.mission.drawer_open = false;
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    kit::status(
                        ui,
                        if self.mission.agent_online {
                            l.t("Agent online", "Agent 在线")
                        } else {
                            l.t("Agent idle", "Agent 空闲")
                        },
                        if self.mission.agent_online {
                            kit::SemanticPalette::from_visuals(ui.visuals()).success
                        } else {
                            ui.visuals().weak_text_color()
                        },
                    );
                    ui.label(format!(
                        "{} {}",
                        self.mission.pending_approvals.len(),
                        l.t("pending approvals", "项待审批")
                    ));
                });
                if let Some(task) = self.mission.tasks.active() {
                    ui.separator();
                    kit::caption(ui, l.t("Active task", "活动任务"));
                    ui.label(task.label);
                    ui.label(format!("{:.1}s", task.elapsed.as_secs_f64()));
                    if !task.detail.is_empty() {
                        ui.weak(task.detail);
                    }
                }
                if let Some(session) = self.mission.latest_session() {
                    ui.separator();
                    kit::caption(ui, l.t("Latest session", "最近会话"));
                    ui.monospace(format!("#{} · {:?}", session.session.0, session.probe));
                    ui.label(format!("{:?} · {} Hz", session.transport, session.clock_hz));
                }
                ui.separator();
                ui.label(l.t("Recent broker activity", "最近 Daemon 活动"));
                let footer_height = kit::CONTROL_HEIGHT + 18.;
                egui::ScrollArea::vertical()
                    .max_height((ui.available_height() - footer_height).max(72.))
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for entry in &self.mission.activity {
                            ui.horizontal_wrapped(|ui| {
                                ui.monospace(&entry.kind);
                                ui.strong(&entry.tool);
                                if entry.ok {
                                    ui.label(&entry.summary);
                                } else {
                                    ui.colored_label(ui.visuals().error_fg_color, &entry.summary);
                                }
                            });
                        }
                    });
                ui.separator();
                if ui
                    .add(kit::danger_button(ui, l.t("Emergency stop", "紧急中止")))
                    .clicked()
                {
                    self.emergency_stop();
                }
            });
    }
}

fn icon_button(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(28., 24.), egui::Sense::click());
    let visuals = ui.style().interact_selectable(&response, selected);
    ui.painter().rect(
        rect,
        f32::from(kit::RADIUS_SM),
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    icon.paint(
        ui.painter(),
        egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(16.)),
        visuals.text_color(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), selected, label)
    });
    response.on_hover_text(label)
}

fn sidebar_badge(
    page: Page,
    gdb: bool,
    console: bool,
    watch: bool,
    approvals: Option<bool>,
    colors: kit::SemanticPalette,
) -> Option<Color32> {
    match page {
        Page::Gdb if gdb => Some(colors.success),
        Page::Rtt if console => Some(colors.success),
        Page::View if watch => Some(colors.success),
        Page::MissionControl => approvals.map(|verified| {
            if verified {
                colors.warning
            } else {
                colors.danger
            }
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_badges_reflect_active_gdb_console_watch_and_approvals() {
        let colors = kit::SemanticPalette::from_visuals(&egui::Visuals::light());
        for page in [Page::Gdb, Page::Rtt, Page::View] {
            assert_eq!(
                sidebar_badge(page, true, true, true, None, colors),
                Some(colors.success)
            );
            assert_eq!(sidebar_badge(page, false, false, false, None, colors), None);
        }
        assert_eq!(
            sidebar_badge(
                Page::MissionControl,
                false,
                false,
                false,
                Some(true),
                colors
            ),
            Some(colors.warning)
        );
        assert_eq!(
            sidebar_badge(
                Page::MissionControl,
                false,
                false,
                false,
                Some(false),
                colors
            ),
            Some(colors.danger)
        );
    }
}
