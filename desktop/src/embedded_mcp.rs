// SPDX-License-Identifier: BSD-3-Clause

//! Optional in-process Streamable HTTP MCP listener for AI Control.

use std::{
    net::{IpAddr, SocketAddr, TcpListener},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
};

use probex_mcp::{http::run_http_listener_until, McpContext, McpServer, ResponseTextMode, Toolset};
use probex_proto::{AgentSafetyPolicy, DaemonPolicy};
use probex_runtime::RuntimeClient;

pub struct EmbeddedMcp {
    shutdown: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    pub url: String,
    pub token: String,
}

impl EmbeddedMcp {
    pub fn start(bind: IpAddr, port: u16) -> Result<Self, String> {
        let listener = TcpListener::bind(SocketAddr::new(bind, port))
            .map_err(|error| format!("bind embedded MCP at {bind}:{port}: {error}"))?;
        let local = listener
            .local_addr()
            .map_err(|error| format!("read embedded MCP address: {error}"))?;
        listener
            .set_nonblocking(false)
            .map_err(|error| format!("configure embedded MCP listener: {error}"))?;
        let token = fresh_token()?;
        let auth = token.clone();
        let shutdown = Arc::new(AtomicBool::new(false));
        let worker_shutdown = shutdown.clone();
        // The embedded MCP endpoint is an Agent surface, never a clone of the
        // Desktop Human connection. Prefer the daemon's agent.token identity
        // so daemon-side policy and approvals remain authoritative.
        let client = RuntimeClient::open_with_policy(DaemonPolicy::Required)
            .unwrap_or_else(|_| RuntimeClient::open());
        let context = McpContext::new(client, "any").with_policy(
            AgentSafetyPolicy::default(),
            Toolset::Full,
            ResponseTextMode::Summary,
        );
        let mut server = McpServer::new(context);
        let worker = thread::spawn(move || {
            if let Err(error) = run_http_listener_until(
                &mut server,
                listener,
                Some(&auth),
                worker_shutdown.as_ref(),
            ) {
                eprintln!("embedded MCP HTTP: {error}");
            }
        });
        Ok(Self {
            shutdown,
            worker: Some(worker),
            url: format!("http://{local}/mcp"),
            token,
        })
    }

    pub fn request_stop(&self) {
        self.shutdown.store(true, Ordering::Release);
    }

    pub fn stop(&mut self) {
        self.request_stop();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for EmbeddedMcp {
    fn drop(&mut self) {
        self.request_stop();
    }
}

fn fresh_token() -> Result<String, String> {
    use std::fmt::Write;
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| format!("generate embedded MCP token: {error}"))?;
    let mut token = String::with_capacity(64);
    for byte in bytes {
        write!(token, "{byte:02x}").expect("writing to a String cannot fail");
    }
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_tokens_are_nonempty_and_vary() {
        let left = fresh_token().unwrap();
        let right = fresh_token().unwrap();
        assert_eq!(left.len(), 64);
        assert!(left.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(left, right);
    }

    #[cfg(feature = "embedded-mcp-http")]
    #[test]
    fn listener_uses_an_ephemeral_loopback_port_and_stops_cleanly() {
        let Ok(mut server) = EmbeddedMcp::start(IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0)
        else {
            // Some sandboxed CI runners deny bind(2) even for loopback.
            return;
        };
        assert!(server.url.ends_with("/mcp"));
        assert!(server.url.contains("127.0.0.1:"));
        server.stop();
    }
}
