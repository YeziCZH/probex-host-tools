// SPDX-License-Identifier: BSD-3-Clause

//! One arbiter for probe-exclusive Desktop work.
//!
//! Flash, GDB, RTT, FPGA and XVC workers all touch the same physical probe.
//! Keeping exclusivity and cancellation in one place prevents two pages from
//! independently deciding that they are allowed to start.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

const HISTORY_LIMIT: usize = 32;

/// Keep completion messages outside the unwind boundary. Session guards run
/// before the UI receives the failure and releases the task reservation.
pub fn run_worker<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|panic| {
        let reason = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("unknown panic");
        Err(format!("Probe worker panicked: {reason}"))
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskKind {
    Discovery,
    Inspection,
    LedWrite,
    VoltageWrite,
    ProbeMaintenance,
    TargetAction,
    Inspector,
    DirectWatch,
    Identify,
    CortexFlash,
    HpmFlash,
    SpiOperation,
    FpgaOperation,
    GdbServer,
    RttCapture,
    XvcBridge,
    McpCheck,
}

impl TaskKind {
    pub fn probe_exclusive(self) -> bool {
        !matches!(self, Self::Discovery | Self::Inspection | Self::McpCheck)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskState {
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct TaskSnapshot {
    pub id: u64,
    pub kind: TaskKind,
    pub label: String,
    pub state: TaskState,
    pub started: Instant,
    pub elapsed: Duration,
    pub detail: String,
    pub cancellable: bool,
}

#[derive(Clone, Debug)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn flag(&self) -> Arc<AtomicBool> {
        self.0.clone()
    }

    pub fn request_cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn check(&self) -> Result<(), String> {
        if self.is_cancelled() {
            Err("Operation cancelled".into())
        } else {
            Ok(())
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

struct ActiveTask {
    snapshot: TaskSnapshot,
    cancel: CancelToken,
}

pub struct ProbeTaskManager {
    next_id: u64,
    exclusive_by_probe: BTreeMap<String, ActiveTask>,
    background: Vec<ActiveTask>,
    history: VecDeque<TaskSnapshot>,
}

impl Default for ProbeTaskManager {
    fn default() -> Self {
        Self {
            next_id: 1,
            exclusive_by_probe: BTreeMap::new(),
            background: Vec::new(),
            history: VecDeque::new(),
        }
    }
}

impl ProbeTaskManager {
    fn task(&mut self, kind: TaskKind, label: String, cancellable: bool) -> ActiveTask {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        ActiveTask {
            snapshot: TaskSnapshot {
                id,
                kind,
                label,
                state: TaskState::Running,
                started: Instant::now(),
                elapsed: Duration::ZERO,
                detail: String::new(),
                cancellable,
            },
            cancel: CancelToken(Arc::new(AtomicBool::new(false))),
        }
    }

    pub fn begin_probe(
        &mut self,
        probe: &str,
        kind: TaskKind,
        label: impl Into<String>,
        cancellable: bool,
    ) -> Result<(u64, CancelToken), TaskSnapshot> {
        debug_assert!(kind.probe_exclusive());
        if let Some(active) = self.active_for(probe) {
            return Err(active);
        }
        let task = self.task(kind, label.into(), cancellable);
        let reservation = (task.snapshot.id, task.cancel.clone());
        self.exclusive_by_probe.insert(probe.to_owned(), task);
        Ok(reservation)
    }

    pub fn begin_background(&mut self, kind: TaskKind, label: impl Into<String>) -> u64 {
        debug_assert!(!kind.probe_exclusive());
        let task = self.task(kind, label.into(), false);
        let id = task.snapshot.id;
        self.background.push(task);
        id
    }

    fn snapshot(task: &ActiveTask) -> TaskSnapshot {
        let mut snapshot = task.snapshot.clone();
        snapshot.elapsed = snapshot.started.elapsed();
        snapshot
    }

    pub fn active_for(&self, probe: &str) -> Option<TaskSnapshot> {
        self.exclusive_by_probe.get(probe).map(Self::snapshot)
    }

    pub fn active(&self) -> Option<TaskSnapshot> {
        self.exclusive_by_probe
            .values()
            .chain(self.background.iter())
            .next()
            .map(Self::snapshot)
    }

    pub fn probe_tasks(&self) -> impl Iterator<Item = TaskSnapshot> + '_ {
        self.exclusive_by_probe.values().map(Self::snapshot)
    }

    fn find_mut(&mut self, id: u64) -> Option<&mut ActiveTask> {
        self.exclusive_by_probe
            .values_mut()
            .chain(self.background.iter_mut())
            .find(|task| task.snapshot.id == id)
    }

    pub fn progress(&mut self, id: u64, detail: impl Into<String>) {
        if let Some(active) = self.find_mut(id).filter(|task| !task.cancel.is_cancelled()) {
            active.snapshot.detail = detail.into();
        }
    }

    pub fn cancel_requested(&self, id: u64) -> bool {
        self.exclusive_by_probe
            .values()
            .any(|task| task.snapshot.id == id && task.cancel.is_cancelled())
    }

    pub fn cancel(&mut self, id: u64) -> Option<TaskKind> {
        let active = self.find_mut(id)?;
        if !active.snapshot.cancellable {
            return None;
        }
        active.cancel.request_cancel();
        active.snapshot.detail = "Cancellation requested".into();
        Some(active.snapshot.kind)
    }

    pub fn finish(&mut self, id: u64, result: Result<(), String>) -> Option<TaskSnapshot> {
        let probe = self
            .exclusive_by_probe
            .iter()
            .find(|(_, task)| task.snapshot.id == id)
            .map(|(probe, _)| probe.clone());
        let mut active = if let Some(probe) = probe {
            self.exclusive_by_probe.remove(&probe)?
        } else {
            let index = self
                .background
                .iter()
                .position(|task| task.snapshot.id == id)?;
            self.background.swap_remove(index)
        };
        active.snapshot.elapsed = active.snapshot.started.elapsed();
        active.snapshot.state = if active.cancel.is_cancelled() {
            TaskState::Cancelled
        } else if result.is_ok() {
            TaskState::Completed
        } else {
            TaskState::Failed
        };
        if let Err(error) = result {
            active.snapshot.detail = error;
        }
        let snapshot = active.snapshot;
        if self.history.len() >= HISTORY_LIMIT {
            self.history.pop_front();
        }
        self.history.push_back(snapshot.clone());
        Some(snapshot)
    }

    pub fn history(&self) -> impl DoubleEndedIterator<Item = &TaskSnapshot> {
        self.history.iter()
    }

    pub fn is_probe_busy(&self, probe: &str) -> bool {
        self.exclusive_by_probe.contains_key(probe)
    }

    pub fn is_any_probe_busy(&self) -> bool {
        !self.exclusive_by_probe.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_unwind_drops_resources_before_reporting_failure() {
        let mut manager = ProbeTaskManager::default();
        let (id, _) = manager
            .begin_probe("probe", TaskKind::CortexFlash, "flash", true)
            .unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let result = run_worker(move || {
            let _owned = tx;
            panic!("simulated worker failure");
        });
        assert!(matches!(
            rx.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        ));
        assert_eq!(manager.finish(id, result).unwrap().state, TaskState::Failed);
        assert!(!manager.is_probe_busy("probe"));
    }

    #[test]
    fn readonly_discovery_runs_concurrently_with_gdb_server() {
        let mut tasks = ProbeTaskManager::default();
        let (gdb, _) = tasks
            .begin_probe("A", TaskKind::GdbServer, "GDB", true)
            .unwrap();
        let discovery = tasks.begin_background(TaskKind::Discovery, "Discover");
        let mcp = tasks.begin_background(TaskKind::McpCheck, "MCP");
        assert_eq!(
            tasks.finish(discovery, Ok(())).unwrap().kind,
            TaskKind::Discovery
        );
        assert_eq!(tasks.finish(mcp, Ok(())).unwrap().kind, TaskKind::McpCheck);
        assert_eq!(tasks.active_for("A").unwrap().id, gdb);
    }

    #[test]
    fn different_probes_can_run_exclusive_tasks_in_parallel() {
        let mut tasks = ProbeTaskManager::default();
        let (first, _) = tasks
            .begin_probe("A", TaskKind::GdbServer, "GDB", true)
            .unwrap();
        let (second, _) = tasks
            .begin_probe("B", TaskKind::CortexFlash, "Flash", true)
            .unwrap();
        assert_ne!(first, second);
        tasks.finish(first, Ok(())).unwrap();
        assert!(!tasks.is_probe_busy("A"));
        assert!(tasks.is_probe_busy("B"));
    }

    #[test]
    fn same_probe_rejects_second_exclusive_task() {
        let mut tasks = ProbeTaskManager::default();
        let (first, _) = tasks
            .begin_probe("A", TaskKind::GdbServer, "GDB", true)
            .unwrap();
        let rejected = tasks
            .begin_probe("A", TaskKind::CortexFlash, "Flash", true)
            .unwrap_err();
        assert_eq!(rejected.id, first);
        assert_eq!(rejected.label, "GDB");
    }

    #[test]
    fn begin_probe_returns_cancel_token_observed_by_worker() {
        let mut tasks = ProbeTaskManager::default();
        let (id, cancel) = tasks
            .begin_probe("A", TaskKind::FpgaOperation, "FPGA", true)
            .unwrap();
        let (send, receive) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            receive.recv().unwrap();
            assert!(cancel.is_cancelled());
        });
        tasks.cancel(id);
        assert!(tasks.is_probe_busy("A"));
        send.send(()).unwrap();
        worker.join().unwrap();
        let snapshot = tasks.finish(id, Err("worker stopped".into())).unwrap();
        assert_eq!(snapshot.state, TaskState::Cancelled);
    }
}
