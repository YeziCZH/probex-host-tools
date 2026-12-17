// SPDX-License-Identifier: BSD-3-Clause

use super::*;

#[test]
fn debounces_incremental_writes_and_ignores_identical_crc() {
    let now = Instant::now();
    let mut watch = FileWatch::default();
    let stable = Stamp {
        modified: SystemTime::UNIX_EPOCH,
        len: 5,
    };
    watch.observe(stable, Some(1), now);
    for len in [8, 11, 15] {
        watch.observe(Stamp { len, ..stable }, None, now);
        assert!(watch.update.is_none());
        assert_eq!(watch.next, Some(now + DEBOUNCE));
    }
    watch.observe(Stamp { len: 15, ..stable }, Some(2), now);
    assert_eq!(watch.update.take(), Some(10));
    // Only a successfully programmed image becomes the new baseline.
    watch.watched_job = Some(WatchedTransfer {
        automatic: true,
        id: 7,
        image: (2, 15),
        reset: false,
    });
    watch.completed(Some(7), true);
    watch.observe(Stamp { len: 15, ..stable }, Some(2), now);
    assert!(watch.update.is_none());
}

#[test]
fn reverting_or_replacing_a_pending_image_uses_the_last_programmed_baseline() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.bin");
    let mut watch = FileWatch::default();
    watch.enable(path.clone());
    let now = Instant::now();
    let observe = |watch: &mut FileWatch, bytes: &[u8]| {
        std::fs::write(&path, bytes).unwrap();
        let (stable, crc) = scan(&path, Some(stamp(&path).unwrap())).unwrap();
        watch.observe(stable, crc, now);
    };
    observe(&mut watch, b"A");
    observe(&mut watch, b"AB");
    assert_eq!(watch.update, Some(1));
    observe(&mut watch, b"ABC");
    assert_eq!(watch.update, Some(2));
    let stable = watch.stable.unwrap();
    let crc = watch.crc.unwrap();
    let staged = stage_image(&path, stable, crc).unwrap().unwrap();
    observe(&mut watch, b"A");
    assert!(watch.update.is_none());
    assert_eq!(std::fs::read(staged.path()).unwrap(), b"ABC");
    assert!(stage_image(&path, stable, crc).unwrap().is_none());
}

#[test]
fn emergency_stop_drops_pending_snapshot_and_reset() {
    let ctx = egui::Context::default();
    let mut app = App::with_daemon(
        &ctx,
        Preferences::default(),
        crate::daemon_control::DaemonSession::for_test(
            probex_runtime::RuntimeClient::with_responder(|_, _| IpcResponse::Probes {
                probes: vec![],
            }),
        ),
        None,
    );
    let context = app.action_context();
    let watch = &mut app.file_watch;
    watch.enable("app.bin".into());
    watch.automatic = true;
    watch.reset = true;
    watch.staged = Some((1, tempfile::NamedTempFile::new().unwrap()));
    watch.watched_job = Some(WatchedTransfer {
        automatic: true,
        id: 42,
        image: (1, 4),
        reset: true,
    });
    assert!(watch.request_program(Path::new("app.bin"), context));
    let generation = watch.generation;
    app.emergency_stop();
    let watch = &mut app.file_watch;
    assert!(watch.enabled && !watch.automatic && !watch.program_requested);
    assert_ne!(watch.generation, generation);
    assert!(watch.staged.is_none());
    assert_eq!(watch.completed(Some(42), true), Some(Completion::Manual));
}

#[test]
fn auto_flash_disarms_after_failure() {
    let mut watch = FileWatch {
        automatic: true,
        watched_job: Some(WatchedTransfer {
            automatic: true,
            id: 10,
            image: (2, 15),
            reset: true,
        }),
        ..Default::default()
    };
    assert_eq!(watch.completed(Some(10), false), Some(Completion::Failed));
    assert!(!watch.automatic);
    assert_eq!(watch.completed(Some(10), true), None);
}

#[test]
fn only_successful_automatic_transfers_release_the_result_window() {
    let ctx = egui::Context::default();
    let mut app = crate::app::e2e_tests::mock_app(&ctx);
    app.file_watch.automatic = true;
    for (id, automatic, ok) in [
        (1, true, true),
        (2, true, true),
        (3, false, true),
        (4, true, false),
    ] {
        app.file_watch.watched_job = Some(WatchedTransfer {
            id,
            image: (id as u32, 123),
            automatic,
            reset: false,
        });
        app.transfer = Some(Transfer {
            task_id: Some(id),
            running: true,
            ..Default::default()
        });
        app.complete_transfer(if ok { Ok(()) } else { Err("failure".into()) });
        assert_eq!(app.transfer.is_none(), automatic && ok);
        assert_eq!(app.file_watch.automatic, ok);
        if ok {
            assert_eq!(app.file_watch.accepted, Some((id as u32, 123)));
        }
    }
}

#[test]
fn pending_flash_cannot_follow_a_changed_bank_or_base_address() {
    let ctx = egui::Context::default();
    let mut app = crate::app::e2e_tests::mock_app(&ctx);
    app.program_mode = ProgrammerMode::Cortex;
    app.cortex.firmware = "app.bin".into();
    app.file_watch.enable("app.bin".into());
    app.file_watch.next = Some(Instant::now() + Duration::from_secs(60));
    for automatic in [true, false] {
        let context = app.action_context();
        if automatic {
            app.file_watch.automatic = true;
            app.file_watch.armed_for = Some(context);
            app.file_watch.reset = true;
            app.cortex.bank += 1;
        } else {
            assert!(app
                .file_watch
                .request_program(Path::new("app.bin"), context));
            app.cortex.address = "0x00001234".into();
        }
        app.file_watch.staged = Some((42, tempfile::NamedTempFile::new().unwrap()));
        app.poll_file_watch(&ctx);
        assert!(app.file_watch.enabled);
        assert!(!app.file_watch.automatic && !app.file_watch.program_requested);
        assert!(!app.file_watch.reset && app.file_watch.staged.is_none());
        assert!(app.transfer.is_none());
    }
}
