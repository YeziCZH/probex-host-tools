// SPDX-License-Identifier: BSD-3-Clause

use super::*;
use probex_proto::{ClientError, DaemonError, IpcResponse};

#[test]
fn stop_cancels_attachment_and_lost_worker_reports_failure_once() {
    use crate::task_manager::{ProbeTaskManager, TaskKind};
    let runtime = probex_runtime::RuntimeClient::with_responder(|_, _| unreachable!());
    let mut state = State::with_runtime(runtime);
    let (_, cancel) = ProbeTaskManager::default()
        .begin_probe("test", TaskKind::RttCapture, "RTT", true)
        .unwrap();
    state.worker = Some((mpsc::channel().0, cancel.clone()));
    state.events = Some(mpsc::channel().1);
    state.stop();
    assert!(cancel.is_cancelled());
    assert!(state.poll().unwrap().is_err());
    assert!(!state.active());
    assert!(state.poll().is_none());
}

#[test]
fn explicit_address_cancels_pending_elf_resolution() {
    let runtime = probex_runtime::RuntimeClient::with_responder(|_, _| IpcResponse::Ok);
    let mut state = State::with_runtime(runtime);
    let (sender, receiver) = mpsc::channel::<AuxResult>();
    state.elf_path = Some("firmware.elf".into());
    state.aux = Some(receiver);

    state.specify_address();
    assert!(state.location_ready());
    assert!(state.aux.is_none());
    assert!(state.workspace().elf.is_none());
    assert!(sender
        .send(Box::new(|_| panic!("stale result applied")))
        .is_err());
}

#[test]
fn failed_elf_resolution_leaves_scan_available() {
    let runtime = probex_runtime::RuntimeClient::with_responder(|_, _| IpcResponse::Ok);
    let mut state = State::with_runtime(runtime);
    let temp = tempfile::tempdir().unwrap();
    state.load_elf(temp.path().join("missing.elf"));
    let result = state
        .aux
        .take()
        .unwrap()
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    result(&mut state);
    assert!(state.location_ready());
    assert!(state.workspace().elf.is_none());
    assert!(!state.status.is_empty());
}

#[test]
fn rtt_uses_the_injected_runtime_and_rebinds() {
    fn client(label: &'static str) -> probex_runtime::RuntimeClient {
        probex_runtime::RuntimeClient::with_responder(move |_, _| IpcResponse::Error {
            error: DaemonError::NotImplemented {
                operation: label.into(),
            },
        })
    }
    fn read_label(state: &mut State) -> String {
        match state.runtime.list_probes().unwrap_err() {
            ClientError::Daemon(DaemonError::NotImplemented { operation }) => operation,
            other => panic!("{other:?}"),
        }
    }
    let mut state = State::with_runtime(client("first"));
    assert_eq!(read_label(&mut state), "first");
    state.set_runtime(client("replacement"));
    assert_eq!(read_label(&mut state), "replacement");
}

#[test]
fn terminal_handles_native_copy_and_raw_control_keys() {
    use crate::task_manager::{ProbeTaskManager, TaskKind};
    use egui::{Event, Key, Modifiers};
    let runtime = probex_runtime::RuntimeClient::with_responder(|_, _| unreachable!());
    let mut state = State::with_runtime(runtime);
    let (_, cancel) = ProbeTaskManager::default()
        .begin_probe("mock", TaskKind::RttCapture, "RTT", true)
        .unwrap();
    let (sender, rx) = mpsc::channel();
    state.worker = Some((sender, cancel));
    let ctx = egui::Context::default();
    let send = |modifiers, events| {
        let _ = ctx.run(
            egui::RawInput {
                modifiers,
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| state.send_terminal_keys(ui));
            },
        );
    };
    send(Modifiers::COMMAND, vec![Event::Copy]);
    assert!(rx.try_recv().is_err());
    send(Modifiers::CTRL.plus(Modifiers::COMMAND), vec![Event::Copy]);
    if cfg!(target_os = "macos") {
        assert!(rx.try_recv().is_err());
    } else {
        assert!(matches!(rx.try_recv(), Ok(Command::Write(bytes)) if bytes == [3]));
    }
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::CTRL,
    };
    send(Modifiers::CTRL, vec![key(Key::C), key(Key::D)]);
    assert!(matches!(rx.try_recv(), Ok(Command::Write(bytes)) if bytes == [3,4]));
}
