// SPDX-License-Identifier: BSD-3-Clause

use super::*;
use crate::daemon_control::DaemonSession;

enum Stage {
    Starting(mpsc::Receiver<App>),
    Ready(Box<App>),
    Failed,
}

pub(crate) struct Desktop {
    native_decorations: bool,
    language: Language,
    stage: Stage,
}

impl Desktop {
    pub(crate) fn launch(ctx: &egui::Context, prefs: Preferences) -> Self {
        let native_decorations = prefs.use_native_decorations;
        let language = prefs.language;
        kit::configure(ctx, prefs.theme.visuals());
        let ctx = ctx.clone();
        let (ready, startup) = mpsc::channel();
        thread::spawn(move || {
            let daemon = DaemonSession::open();
            let app = App::with_daemon(&ctx, prefs, daemon, preference_path());
            let _ = ready.send(app);
            ctx.request_repaint();
        });
        Self {
            native_decorations,
            language,
            stage: Stage::Starting(startup),
        }
    }
}

impl eframe::App for Desktop {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Stage::Starting(startup) = &self.stage {
            match startup.try_recv() {
                Ok(app) => self.stage = Stage::Ready(Box::new(app)),
                Err(mpsc::TryRecvError::Disconnected) => self.stage = Stage::Failed,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        match &mut self.stage {
            Stage::Ready(app) => app.update(ctx, frame),
            Stage::Starting(_) | Stage::Failed => {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.centered_and_justified(|ui| {
                        if matches!(self.stage, Stage::Failed) {
                            ui.label(
                                self.language
                                    .t("Desktop could not finish starting.", "桌面端启动失败。"),
                            );
                        } else {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(self.language.t("Starting ProbeX…", "正在启动 ProbeX…"));
                            });
                        }
                    });
                });
                // Until the custom title bar is ready, keep the progress window
                // repainting and allow Escape to close it.
                if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                ctx.request_repaint_after(Duration::from_millis(150));
            }
        }
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if let Stage::Ready(app) = &self.stage {
            app.clear_color(visuals)
        } else if self.native_decorations {
            egui::Rgba::from(visuals.panel_fill).to_array()
        } else {
            [0.; 4]
        }
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let Stage::Ready(app) = &mut self.stage {
            app.on_exit(gl);
        }
    }
}
