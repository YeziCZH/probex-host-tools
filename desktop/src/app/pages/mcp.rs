// SPDX-License-Identifier: BSD-3-Clause

use super::super::*;
use crate::mission_control::McpPanel;

impl App {
    pub(crate) fn mcp_connection_card(&mut self, ui: &mut egui::Ui) {
        let l = self.prefs.language;
        kit::card(
            ui,
            l.t("Connect an AI assistant (MCP)", "接入 AI 助手（MCP）"),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(
                        &mut self.mission.mcp_panel,
                        McpPanel::Stdio,
                        l.t("stdio (Recommended)", "stdio（推荐）"),
                    );
                    ui.selectable_value(
                        &mut self.mission.mcp_panel,
                        McpPanel::EmbeddedHttp,
                        l.t("Embedded HTTP (Optional)", "内嵌 HTTP（可选）"),
                    );
                });
                ui.separator();
                match self.mission.mcp_panel {
                    McpPanel::Stdio => self.mcp_stdio_panel(ui),
                    McpPanel::EmbeddedHttp => self.mcp_embedded_panel(ui),
                }
            },
        );
    }

    fn mcp_stdio_panel(&mut self, ui: &mut egui::Ui) {
        let l = self.prefs.language;
        file_field(
            ui,
            l,
            l.t("Executable", "可执行程序"),
            &mut self.mcp_path,
            "probex-mcp",
            &[],
        );
        let probe = if self.selected.is_empty() {
            "any".to_owned()
        } else {
            self.selected.clone()
        };
        let config = serde_json::json!({
            "mcpServers": {
                "probex": {
                    "command": self.mcp_path.trim(),
                    "args": ["--probe", probe]
                }
            }
        });
        let config = serde_json::to_string_pretty(&config).unwrap_or_default();
        kit::caption(ui, l.t("Configuration preview", "配置预览"));
        kit::code(ui, &config);
        ui.horizontal_wrapped(|ui| {
            kit::copy_button(
                ui,
                "mcp-stdio-config",
                l.t("Copy configuration", "一键复制配置"),
                crate::app::i18n::copied(l),
                &config,
            );
            if ui
                .add_enabled(
                    !self.mcp_checking && !self.mcp_path.trim().is_empty(),
                    egui::Button::new(l.t("Test connection", "测试连接")),
                )
                .clicked()
            {
                let Some(task_id) = self.begin_task(
                    crate::task_manager::TaskKind::McpCheck,
                    "MCP stdio handshake",
                    false,
                ) else {
                    return;
                };
                self.mcp_checking = true;
                self.mcp_task = Some(task_id);
                self.mcp_test = None;
                let tx = self.tx.clone();
                let program = self.mcp_path.trim().to_owned();
                let probe = probe;
                thread::spawn(move || {
                    let _ = tx.send(Message::McpDone(crate::mcp::check(&program, &probe)));
                });
            }
            if self.mcp_checking {
                ui.spinner();
            }
        });
        if let Some(result) = &self.mcp_test {
            match result {
                Ok(count) => {
                    kit::status(
                        ui,
                        &format!(
                            "{} · {count} {}",
                            l.t("Handshake passed", "握手通过"),
                            l.t("tools", "个工具")
                        ),
                        kit::SemanticPalette::from_visuals(ui.visuals()).success,
                    );
                }
                Err(error) => {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
            }
        }
        ui.label(l.t(
            "The MCP client starts this process and connects over stdio.",
            "MCP 客户端会启动此进程，并通过 stdio 连接。",
        ));
    }

    fn mcp_embedded_panel(&mut self, ui: &mut egui::Ui) {
        let l = self.prefs.language;
        #[cfg(feature = "embedded-mcp-http")]
        {
            ui.label(l.t(
                "Optional local HTTP listener. It connects as an Agent while Desktop remains the Human approver.",
                "可选的本地 HTTP 监听器；它以 Agent 身份连接，Desktop 保持 Human 审批者身份。",
            ));
            if self.mission.embedded_mcp_running {
                ui.label(format!("Endpoint: {}", self.mission.embedded_mcp_url));
                ui.label(format!("Bearer token: {}", self.mission.embedded_mcp_token));
                let config = serde_json::json!({
                    "url": self.mission.embedded_mcp_url,
                    "headers": {
                        "Authorization": format!("Bearer {}", self.mission.embedded_mcp_token)
                    }
                });
                let config = serde_json::to_string_pretty(&config).unwrap_or_default();
                kit::code(ui, &config);
                ui.horizontal_wrapped(|ui| {
                    kit::copy_button(
                        ui,
                        "mcp-http-config",
                        l.t("Copy HTTP MCP config", "复制 HTTP MCP 配置"),
                        crate::app::i18n::copied(l),
                        &config,
                    );
                    if ui
                        .button(l.t("Stop embedded MCP", "停止内嵌 MCP"))
                        .clicked()
                    {
                        self.stop_embedded_mcp();
                    }
                });
            } else if self.async_ops.embedded_mcp_pending() {
                ui.spinner();
            } else if ui
                .button(l.t("Start embedded MCP", "启动内嵌 MCP"))
                .clicked()
            {
                self.start_embedded_mcp();
            }
        }
        #[cfg(not(feature = "embedded-mcp-http"))]
        {
            ui.label(l.t(
                "Rebuild Desktop with --features embedded-mcp-http to enable the in-process HTTP MCP listener.",
                "使用 --features embedded-mcp-http 重新构建 Desktop 可启用进程内 HTTP MCP。",
            ));
        }
    }
}
