// SPDX-License-Identifier: BSD-3-Clause

use std::{
    io::{self, BufWriter, Write},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    thread::{self, JoinHandle},
};

use crate::app::Language;
use eframe::egui;

const CHUNK: usize = 8192;
const DEPTH: usize = 96;

#[derive(Clone, Default)]
pub(crate) struct Feed(Arc<Mutex<Option<Arc<Sink>>>>);

struct Sink {
    sender: mpsc::SyncSender<Vec<u8>>,
    paused: AtomicBool,
}

impl Feed {
    pub(crate) fn record(&self, bytes: &[u8]) {
        let sink = self.0.lock().unwrap().clone();
        if let Some(sink) = sink.filter(|sink| !sink.paused.load(Ordering::Relaxed)) {
            for chunk in bytes.chunks(CHUNK) {
                if sink.sender.send(chunk.to_vec()).is_err() {
                    break;
                }
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Recorder {
    pub(crate) feed: Feed,
    worker: Option<JoinHandle<io::Result<()>>>,
    bytes: Arc<AtomicU64>,
    error: Option<String>,
}

impl Recorder {
    fn start(&mut self, path: PathBuf) {
        if self.worker.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::sync_channel::<Vec<u8>>(DEPTH);
        *self.feed.0.lock().unwrap() = Some(Arc::new(Sink {
            sender,
            paused: AtomicBool::new(false),
        }));
        self.error = None;
        self.bytes.store(0, Ordering::Relaxed);
        let bytes = Arc::clone(&self.bytes);
        self.worker = Some(thread::spawn(move || {
            let mut file = BufWriter::with_capacity(CHUNK * 4, std::fs::File::create(path)?);
            for chunk in receiver {
                file.write_all(&chunk)?;
                bytes.fetch_add(chunk.len() as u64, Ordering::Relaxed);
            }
            file.flush()
        }));
    }

    fn stop(&mut self) {
        self.feed.0.lock().unwrap().take();
    }

    pub(crate) fn finish(&mut self) {
        self.stop();
        if let Some(worker) = self.worker.take() {
            self.error = match worker.join() {
                Ok(Ok(())) => None,
                Ok(Err(error)) => Some(error.to_string()),
                Err(_) => Some("Recording worker failed".into()),
            };
        }
    }

    pub(crate) fn show(&mut self, ui: &mut egui::Ui, l: Language, enabled: bool) {
        if self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.is_finished())
        {
            self.finish();
        }
        if self.worker.is_none() {
            if ui
                .add_enabled(enabled, egui::Button::new(l.t("Record…", "录制…")))
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("console.log")
                    .save_file()
                {
                    self.start(path);
                }
            }
        } else {
            let sink = self.feed.0.lock().unwrap().clone();
            if let Some(sink) = sink {
                let paused = sink.paused.load(Ordering::Relaxed);
                ui.label(format!(
                    "{} · {:.2} MiB",
                    if paused {
                        l.t("Paused", "已暂停")
                    } else {
                        "REC"
                    },
                    self.bytes.load(Ordering::Relaxed) as f64 / (1024. * 1024.)
                ));
                if ui
                    .button(if paused {
                        l.t("Resume", "继续")
                    } else {
                        l.t("Pause", "暂停")
                    })
                    .clicked()
                {
                    sink.paused.store(!paused, Ordering::Relaxed);
                }
                if ui.button(l.t("Stop recording", "停止录制")).clicked() {
                    self.stop();
                }
            } else {
                ui.spinner();
                ui.label(l.t("Flushing recording…", "正在保存录制…"));
            }
        }
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn uart_shutdown_flushes_the_final_short_read() {
        use serialport::SerialPort as _;
        use std::time::{Duration, Instant};

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tail.log");
        let (mut peer, port) = serialport::TTYPort::pair().unwrap();
        let mut uart = crate::uart_ui::State::default();
        uart.recorder.start(path.clone());
        uart.test_connect(&egui::Context::default(), port.name().unwrap());
        let deadline = Instant::now() + Duration::from_secs(3);
        while !uart.active() {
            assert!(Instant::now() < deadline);
            uart.poll();
            thread::park_timeout(Duration::from_millis(1));
        }
        peer.write_all(b"tail1234").unwrap();
        // No sleep or UI polling between writing and initiating shutdown.
        uart.shutdown();
        assert_eq!(std::fs::read(path).unwrap(), b"tail1234");
    }

    #[test]
    fn streaming_recorder_writes_large_log_with_bounded_memory_and_clean_flush() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("console.log");
        let mut recorder = Recorder::default();
        recorder.start(path.clone());
        let mut bytes = [0xa5u8; CHUNK];
        for index in 0..6400u32 {
            bytes[..4].copy_from_slice(&index.to_le_bytes());
            recorder.feed.record(&bytes);
        }
        recorder.finish();
        assert!(recorder.error.is_none());
        use std::io::Read as _;
        let mut saved = std::io::BufReader::new(std::fs::File::open(path).unwrap());
        let mut chunk = [0; CHUNK];
        for index in 0..6400u32 {
            saved.read_exact(&mut chunk).unwrap();
            bytes[..4].copy_from_slice(&index.to_le_bytes());
            assert_eq!(chunk.as_slice(), bytes.as_slice());
        }
        assert_eq!(saved.read(&mut chunk).unwrap(), 0);
        assert!(std::hint::black_box(CHUNK * DEPTH) < 2 * 1024 * 1024);
    }
}
