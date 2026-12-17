// SPDX-License-Identifier: BSD-3-Clause

//! Desktop ownership of the foreground `probexd` connection.

use probex_proto::PrincipalRole;
use probex_runtime::RuntimeClient;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DaemonSource {
    InProcess,
    Managed,
    External,
}

#[derive(Clone, Debug)]
pub struct DaemonStatus {
    pub source: DaemonSource,
    pub managed_child_pid: Option<u32>,
    pub kernel_server_pid: Option<u32>,
    pub bootstrap_peer_pid: Option<u32>,
    pub process_path: Option<String>,
    pub process_command: Option<String>,
    pub role: Option<PrincipalRole>,
    pub message: String,
}

impl DaemonStatus {
    fn in_process(message: impl Into<String>) -> Self {
        Self {
            source: DaemonSource::InProcess,
            managed_child_pid: None,
            kernel_server_pid: None,
            bootstrap_peer_pid: None,
            process_path: None,
            process_command: None,
            role: None,
            message: message.into(),
        }
    }

    pub fn is_external(&self) -> bool {
        self.source == DaemonSource::External
    }

    pub fn is_managed(&self) -> bool {
        self.source == DaemonSource::Managed
    }
}

pub struct DaemonSession {
    pub client: RuntimeClient,
    pub status: DaemonStatus,
    #[cfg(unix)]
    child: Option<std::process::Child>,
}

impl DaemonSession {
    #[doc(hidden)]
    pub fn for_test(client: RuntimeClient) -> Self {
        Self {
            client,
            status: DaemonStatus::in_process("test runtime"),
            #[cfg(unix)]
            child: None,
        }
    }

    pub fn open() -> Self {
        #[cfg(unix)]
        {
            unix::open()
        }
        #[cfg(not(unix))]
        {
            Self {
                client: RuntimeClient::open(),
                status: DaemonStatus::in_process("probexd is only available on Unix builds"),
            }
        }
    }

    /// Connect to an existing daemon using the challenge printed by its TTY.
    pub fn connect_external_human(challenge: String) -> Result<Self, String> {
        #[cfg(unix)]
        {
            unix::connect_external_human(challenge)
        }
        #[cfg(not(unix))]
        {
            let _ = challenge;
            Err("external Human challenge is only supported on Unix builds".into())
        }
    }

    /// Terminate a kernel-verified external daemon after an explicit UI
    /// confirmation, then relaunch Desktop's managed child.
    pub fn restart_external_as_managed(
        status: &DaemonStatus,
    ) -> Result<(Self, Option<String>), String> {
        #[cfg(unix)]
        {
            unix::restart_external_as_managed(status)
        }
        #[cfg(not(unix))]
        {
            let _ = status;
            Err("managed probexd restart is only supported on Unix builds".into())
        }
    }
}

impl Drop for DaemonSession {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            if matches!(child.try_wait(), Ok(None)) {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
        }
    }
}

#[cfg(unix)]
mod unix {
    use std::{
        io,
        os::{
            fd::AsRawFd,
            unix::{net::UnixStream, process::CommandExt},
        },
        path::PathBuf,
        process::{Command, Stdio},
    };

    use probex_proto::{DaemonClientAuth, PrincipalRole};
    use probex_runtime::{
        ipc::{auth::default_endpoint, client::DaemonClient},
        RuntimeClient,
    };

    use super::{DaemonSession, DaemonSource, DaemonStatus};

    const BOOTSTRAP_FD: i32 = 3;

    pub(super) fn open() -> DaemonSession {
        let endpoint = default_endpoint();
        if endpoint.exists() {
            match DaemonClient::connect_with_auth(
                &endpoint,
                "probex-desktop",
                DaemonClientAuth::Observer,
            ) {
                Ok(client) => return external(client),
                Err(error) => {
                    let reason =
                        format!("external probexd endpoint could not be authenticated: {error}");
                    return match managed() {
                        Ok(session) => session,
                        Err(managed_error) => fallback(format!("{reason}; {managed_error}")),
                    };
                }
            }
        }

        match managed() {
            Ok(session) => session,
            Err(error) => fallback(error),
        }
    }

    fn external(client: DaemonClient) -> DaemonSession {
        let ack = client.hello_ack();
        let kernel_server_pid = client.kernel_server_pid();
        let process_path = kernel_server_pid.and_then(linux_process_path);
        let process_command = kernel_server_pid.and_then(linux_process_command);
        let status = DaemonStatus {
            source: DaemonSource::External,
            managed_child_pid: None,
            kernel_server_pid,
            bootstrap_peer_pid: ack.bootstrap_peer_pid,
            process_path,
            process_command,
            role: Some(ack.role),
            message:
                "An external probexd owns the endpoint. Verify its process before trusting approvals."
                    .into(),
        };
        DaemonSession {
            client: RuntimeClient::from_daemon_client(client),
            status,
            child: None,
        }
    }

    fn managed() -> Result<DaemonSession, String> {
        let executable = probexd_path()?;
        let (parent_stream, child_stream) = UnixStream::pair()
            .map_err(|error| format!("create Human bootstrap socketpair: {error}"))?;
        let child_fd = child_stream.as_raw_fd();
        let mut command = Command::new(&executable);
        command
            .arg("--human-bootstrap-fd")
            .arg(BOOTSTRAP_FD.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());
        // SAFETY: the closure only performs dup2/fcntl on descriptors owned by
        // this process before exec. It does not allocate or access shared Rust
        // state, satisfying `pre_exec`'s async-signal-safety requirements.
        unsafe {
            command.pre_exec(move || {
                if child_fd != BOOTSTRAP_FD && libc::dup2(child_fd, BOOTSTRAP_FD) < 0 {
                    return Err(io::Error::last_os_error());
                }
                let flags = libc::fcntl(BOOTSTRAP_FD, libc::F_GETFD);
                if flags < 0
                    || libc::fcntl(BOOTSTRAP_FD, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0
                {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut child = command
            .spawn()
            .map_err(|error| format!("spawn {}: {error}", executable.display()))?;
        let managed_child_pid = child.id();
        drop(child_stream);

        let client = match DaemonClient::connect_stream(
            parent_stream,
            "probex-desktop",
            DaemonClientAuth::HumanChallenge {
                challenge: String::new(),
            },
            managed_child_pid,
        ) {
            Ok(client) => client,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("managed probexd handshake failed: {error}"));
            }
        };
        let ack = client.hello_ack();
        let kernel_server_pid = client
            .kernel_server_pid()
            .ok_or_else(|| "managed probexd did not provide a kernel-verified PID".to_owned())?;
        if ack.role != PrincipalRole::Human {
            let _ = child.kill();
            let _ = child.wait();
            return Err("managed bootstrap did not authenticate as Human".into());
        }
        if kernel_server_pid != managed_child_pid {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "managed PID {managed_child_pid} disagrees with kernel peer PID {}",
                kernel_server_pid
            ));
        }
        if ack
            .bootstrap_peer_pid
            .is_some_and(|pid| pid != std::process::id())
        {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "bootstrap peer PID {} does not match Desktop PID {}",
                ack.bootstrap_peer_pid.unwrap_or_default(),
                std::process::id()
            ));
        }
        let status = DaemonStatus {
            source: DaemonSource::Managed,
            managed_child_pid: Some(managed_child_pid),
            kernel_server_pid: Some(kernel_server_pid),
            bootstrap_peer_pid: ack.bootstrap_peer_pid,
            process_path: linux_process_path(managed_child_pid),
            process_command: linux_process_command(managed_child_pid),
            role: Some(ack.role),
            message: "probexd was launched by Desktop over an anonymous Human bootstrap pipe."
                .into(),
        };
        Ok(DaemonSession {
            client: RuntimeClient::from_daemon_client(client),
            status,
            child: Some(child),
        })
    }

    fn probexd_path() -> Result<PathBuf, String> {
        if let Some(path) = std::env::var_os("PROBEX_PROBEXD") {
            let path = PathBuf::from(path);
            if path.is_file() {
                return Ok(path);
            }
            return Err(format!("PROBEX_PROBEXD is not a file: {}", path.display()));
        }
        let current = std::env::current_exe()
            .map_err(|error| format!("locate Desktop executable: {error}"))?;
        let name = if cfg!(windows) {
            "probexd.exe"
        } else {
            "probexd"
        };
        let candidate = current.with_file_name(name);
        if candidate.is_file() {
            Ok(candidate)
        } else {
            Err(format!(
                "probexd was not found next to Desktop ({})",
                candidate.display()
            ))
        }
    }

    fn fallback(reason: String) -> DaemonSession {
        DaemonSession {
            client: RuntimeClient::open(),
            status: DaemonStatus::in_process(format!(
                "{reason}. Desktop is using in-process USB; agent approvals are unavailable."
            )),
            child: None,
        }
    }

    pub(super) fn connect_external_human(challenge: String) -> Result<DaemonSession, String> {
        let endpoint = default_endpoint();
        let client = DaemonClient::connect_with_auth(
            &endpoint,
            "probex-desktop",
            DaemonClientAuth::HumanChallenge { challenge },
        )
        .map_err(|error| format!("external Human challenge failed: {error}"))?;
        if client.hello_ack().role != PrincipalRole::Human {
            return Err("external probexd did not authenticate Desktop as Human".into());
        }
        let kernel_server_pid = client
            .kernel_server_pid()
            .ok_or_else(|| "external probexd did not provide a kernel-verified PID".to_owned())?;
        let ack = client.hello_ack();
        let bootstrap_peer_pid = ack.bootstrap_peer_pid;
        let role = ack.role;
        Ok(DaemonSession {
            client: RuntimeClient::from_daemon_client(client),
            status: DaemonStatus {
                source: DaemonSource::External,
                managed_child_pid: None,
                kernel_server_pid: Some(kernel_server_pid),
                bootstrap_peer_pid,
                process_path: linux_process_path(kernel_server_pid),
                process_command: linux_process_command(kernel_server_pid),
                role: Some(role),
                message: "External probexd was manually verified with its Human challenge.".into(),
            },
            child: None,
        })
    }

    pub(super) fn restart_external_as_managed(
        status: &DaemonStatus,
    ) -> Result<(DaemonSession, Option<String>), String> {
        if !status.is_external() {
            return Err("only an external daemon can be restarted from this action".into());
        }
        let pid = status
            .kernel_server_pid
            .ok_or_else(|| "external daemon has no kernel-verified PID".to_owned())?;
        verify_owned_probexd(pid)?;
        let result = unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
        if result != 0 {
            return Err(format!(
                "terminate external probexd {pid}: {}",
                io::Error::last_os_error()
            ));
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            let alive = unsafe { libc::kill(pid as libc::pid_t, 0) } == 0;
            if !alive {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let replacement = open();
        let warning = (!replacement.status.is_managed()).then(|| {
            format!(
                "External daemon stopped, but managed restart failed: {}",
                replacement.status.message
            )
        });
        Ok((replacement, warning))
    }

    fn verify_owned_probexd(pid: u32) -> Result<(), String> {
        if pid == std::process::id() {
            return Err("refusing to terminate Desktop itself".into());
        }
        #[cfg(target_os = "linux")]
        {
            let status = std::fs::read_to_string(format!("/proc/{pid}/status"))
                .map_err(|error| format!("read /proc/{pid}/status: {error}"))?;
            let uid = status
                .lines()
                .find_map(|line| line.strip_prefix("Uid:"))
                .and_then(|line| line.split_whitespace().next())
                .and_then(|value| value.parse::<u32>().ok())
                .ok_or_else(|| format!("could not verify owner of process {pid}"))?;
            if uid != unsafe { libc::geteuid() } {
                return Err(format!("process {pid} is not owned by the current user"));
            }
            if let Some(path) = linux_process_path(pid) {
                let name = PathBuf::from(path)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or_default()
                    .to_owned();
                if !name.contains("probexd") {
                    return Err(format!("process {pid} does not look like probexd: {name}"));
                }
            }
        }
        let present = unsafe { libc::kill(pid as libc::pid_t, 0) } == 0;
        if !present {
            return Err(format!("process {pid} is no longer running"));
        }
        Ok(())
    }

    fn linux_process_path(pid: u32) -> Option<String> {
        std::fs::read_link(format!("/proc/{pid}/exe"))
            .ok()
            .map(|path| path.display().to_string())
    }

    fn linux_process_command(pid: u32) -> Option<String> {
        let bytes = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
        let command = bytes
            .split(|byte| *byte == 0)
            .filter(|part| !part.is_empty())
            .map(|part| String::from_utf8_lossy(part).into_owned())
            .collect::<Vec<_>>()
            .join(" ");
        (!command.is_empty()).then_some(command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_source_is_explicitly_warned() {
        let status = DaemonStatus {
            source: DaemonSource::External,
            managed_child_pid: None,
            kernel_server_pid: Some(41),
            bootstrap_peer_pid: None,
            process_path: None,
            process_command: None,
            role: Some(PrincipalRole::ObserverOnly),
            message: "external".into(),
        };
        assert!(status.is_external());
        assert!(!status.is_managed());
    }
}
