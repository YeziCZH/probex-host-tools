// SPDX-License-Identifier: BSD-3-Clause

use std::{
    io::{self, ErrorKind},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender, SyncSender, TrySendError},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

use eframe::egui;
use probex_core::ProbeInfo;
use probex_runtime::RttBridge;
use serialport::{
    DataBits, FlowControl, Parity, SerialPort, SerialPortInfo, SerialPortType, StopBits,
};

const READ_TIMEOUT: Duration = Duration::from_millis(15);
const BATCH_LIMIT: usize = 8192;
const BATCH_INTERVAL: Duration = Duration::from_millis(18);
const QUEUE_DEPTH: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SerialConfig {
    pub baud: u32,
    pub data_bits: DataBits,
    pub parity: Parity,
    pub stop_bits: StopBits,
    pub flow_control: FlowControl,
}

impl Default for SerialConfig {
    fn default() -> Self {
        Self {
            baud: 115_200,
            data_bits: DataBits::Eight,
            parity: Parity::None,
            stop_bits: StopBits::One,
            flow_control: FlowControl::None,
        }
    }
}

impl SerialConfig {
    pub(crate) fn framing_short(self) -> String {
        let bits = match self.data_bits {
            DataBits::Five => '5',
            DataBits::Six => '6',
            DataBits::Seven => '7',
            DataBits::Eight => '8',
        };
        let parity = match self.parity {
            Parity::None => 'N',
            Parity::Odd => 'O',
            Parity::Even => 'E',
        };
        let stop = match self.stop_bits {
            StopBits::One => '1',
            StopBits::Two => '2',
        };
        match self.flow_control {
            FlowControl::None => format!("{bits}{parity}{stop}"),
            FlowControl::Software => format!("{bits}{parity}{stop} XON"),
            FlowControl::Hardware => format!("{bits}{parity}{stop} RTS/CTS"),
        }
    }
}

pub(crate) enum Command {
    Write(Vec<u8>),
    Rts(bool),
    Dtr(bool),
    Break(Duration),
    Bridge(u16, bool),
    StopBridge,
    #[cfg(unix)]
    OpenPty,
    #[cfg(unix)]
    ClosePty,
}

pub(crate) enum Status {
    Open {
        rts_supported: bool,
        dtr_supported: bool,
    },
    Bridge(String),
    Pty(String),
    Error(String),
    Closed,
}

pub(crate) struct Worker {
    pub commands: SyncSender<Command>,
    pub data: Receiver<Vec<u8>>,
    pub status: Receiver<Status>,
    pub dropped: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Worker {
    /// Wait for the final read before closing the recording feed on application exit.
    pub fn finish(mut self) {
        self.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(crate) fn inventory() -> Result<Vec<SerialPortInfo>, String> {
    let mut ports = serialport::available_ports().map_err(|error| error.to_string())?;
    ports.sort_unstable_by(|a, b| a.port_name.cmp(&b.port_name));
    Ok(ports)
}

pub(crate) fn belongs_to(port: &SerialPortInfo, probe: &ProbeInfo) -> bool {
    let SerialPortType::UsbPort(usb) = &port.port_type else {
        return false;
    };
    if (usb.vid, usb.pid) != (probe.vendor_id, probe.product_id) {
        return false;
    }
    if let Some(serial) = probe
        .serial_number
        .as_deref()
        .filter(|serial| !serial.is_empty())
    {
        if let Some(candidate) = usb
            .serial_number
            .as_deref()
            .filter(|serial| !serial.is_empty())
        {
            return serial == candidate;
        }
    }
    usb.location.as_ref().is_some_and(|location| {
        !probe.port_path.is_empty()
            && location.port_chain() == probe.port_path
            && location.bus_id().trim_start_matches('0') == probe.bus_id.trim_start_matches('0')
    })
}

pub(crate) fn start(
    path: String,
    config: SerialConfig,
    repaint: egui::Context,
    recording: crate::rtt_ui::recorder::Feed,
) -> Worker {
    let (commands, input) = mpsc::sync_channel(32);
    let (output, data) = mpsc::sync_channel(QUEUE_DEPTH);
    let (events, status) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let dropped = Arc::new(AtomicUsize::new(0));
    let worker_stop = Arc::clone(&stop);
    let worker_dropped = Arc::clone(&dropped);
    let thread = thread::spawn(move || {
        let run = (|| {
            if worker_stop.load(Ordering::Acquire) {
                return Ok(());
            }
            let mut port = serialport::new(path, config.baud)
                .data_bits(config.data_bits)
                .parity(config.parity)
                .stop_bits(config.stop_bits)
                .flow_control(config.flow_control)
                .timeout(READ_TIMEOUT)
                .open()
                .map_err(|error| error.to_string())?;
            let rts_supported = config.flow_control != FlowControl::Hardware
                && port.write_request_to_send(false).is_ok();
            let dtr_supported = port.write_data_terminal_ready(false).is_ok();
            let _ = events.send(Status::Open {
                rts_supported,
                dtr_supported,
            });
            repaint.request_repaint();
            stream(
                port.as_mut(),
                input,
                &output,
                &events,
                &worker_stop,
                &worker_dropped,
                |bytes| recording.record(bytes),
                || repaint.request_repaint(),
            )
            .map_err(|error| error.to_string())
        })();
        if let Err(error) = run {
            let _ = events.send(Status::Error(error));
        }
        let _ = events.send(Status::Bridge(String::new()));
        let _ = events.send(Status::Pty(String::new()));
        let _ = events.send(Status::Closed);
        repaint.request_repaint();
    });
    Worker {
        commands,
        data,
        status,
        dropped,
        stop,
        thread: Some(thread),
    }
}

fn clear_endpoint(
    endpoint: &mut Option<RttBridge>,
    events: &Sender<Status>,
    error: Option<String>,
) {
    *endpoint = None;
    if let Some(error) = error {
        let _ = events.send(Status::Error(error));
    }
    let _ = events.send(Status::Bridge(String::new()));
    let _ = events.send(Status::Pty(String::new()));
}

#[allow(clippy::too_many_arguments)]
fn stream(
    port: &mut dyn SerialPort,
    input: Receiver<Command>,
    output: &SyncSender<Vec<u8>>,
    events: &Sender<Status>,
    stop: &AtomicBool,
    dropped: &AtomicUsize,
    on_receive: impl Fn(&[u8]),
    on_publish: impl Fn(),
) -> io::Result<()> {
    let mut batch = Vec::with_capacity(BATCH_LIMIT);
    let mut last_send = Instant::now();
    let mut bytes = [0u8; BATCH_LIMIT];
    let mut endpoint: Option<RttBridge> = None;
    let mut break_until: Option<Instant> = None;

    let result = loop {
        // A stop may race with bytes already in the driver. Allow one final
        // timeout-bounded read without draining a continuously transmitting port.
        let stopping = stop.load(Ordering::Acquire);
        if break_until.is_some_and(|deadline| Instant::now() >= deadline) {
            let _ = port.clear_break();
            break_until = None;
        }
        while !stop.load(Ordering::Acquire) {
            let Ok(command) = input.try_recv() else { break };
            match command {
                Command::Write(_) if endpoint.as_ref().is_some_and(RttBridge::owns_input) => {
                    let _ = events.send(Status::Error("External UART endpoint owns input".into()));
                    on_publish();
                }
                Command::Write(bytes) => {
                    if let Err(error) = port.write_all(&bytes) {
                        let _ = clear_break_if_active(port, break_until);
                        return Err(error);
                    }
                }
                Command::Rts(enabled) => {
                    if let Err(error) = port.write_request_to_send(enabled) {
                        let _ = events.send(Status::Error(error.to_string()));
                        on_publish();
                    }
                }
                Command::Dtr(enabled) => {
                    if let Err(error) = port.write_data_terminal_ready(enabled) {
                        let _ = events.send(Status::Error(error.to_string()));
                        on_publish();
                    }
                }
                Command::Break(duration) => match port.set_break() {
                    Ok(()) => break_until = Some(Instant::now() + duration),
                    Err(error) => {
                        let _ = events.send(Status::Error(error.to_string()));
                        on_publish();
                    }
                },
                Command::Bridge(tcp_port, telnet) => match RttBridge::tcp(tcp_port, telnet) {
                    Ok(bridge) => {
                        let address = bridge.endpoint();
                        let _ = events.send(Status::Pty(String::new()));
                        let _ = events.send(Status::Bridge(address));
                        endpoint = Some(bridge);
                        on_publish();
                    }
                    Err(error) => {
                        clear_endpoint(&mut endpoint, events, Some(error.to_string()));
                        on_publish();
                    }
                },
                Command::StopBridge => {
                    clear_endpoint(&mut endpoint, events, None);
                    on_publish();
                }
                #[cfg(unix)]
                Command::OpenPty => match RttBridge::pty() {
                    Ok(pty) => {
                        let path = pty.endpoint();
                        let _ = events.send(Status::Bridge(String::new()));
                        let _ = events.send(Status::Pty(path));
                        endpoint = Some(pty);
                        on_publish();
                    }
                    Err(error) => {
                        clear_endpoint(&mut endpoint, events, Some(error.to_string()));
                        on_publish();
                    }
                },
                #[cfg(unix)]
                Command::ClosePty => {
                    clear_endpoint(&mut endpoint, events, None);
                    on_publish();
                }
            }
        }
        if !stopping {
            if let Some(bridge) = endpoint.as_mut() {
                match bridge.tick(true) {
                    Ok(tx) if !tx.is_empty() => {
                        if let Err(error) = port.write_all(&tx) {
                            let _ = clear_break_if_active(port, break_until);
                            return Err(error);
                        }
                    }
                    Ok(_) => {}
                    Err(error) => {
                        clear_endpoint(&mut endpoint, events, Some(error));
                        on_publish();
                    }
                }
            }
        }
        let read = port.read(&mut bytes[..BATCH_LIMIT - batch.len()]);
        match read {
            Ok(0) => {}
            Ok(n) => {
                // Recording must not depend on when the UI batch is published.
                on_receive(&bytes[..n]);
                if let Some(bridge) = endpoint.as_mut() {
                    if let Err(error) = bridge.enqueue(&bytes[..n]) {
                        clear_endpoint(&mut endpoint, events, Some(error));
                        on_publish();
                    }
                }
                batch.extend_from_slice(&bytes[..n]);
            }
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted
                ) => {}
            Err(error) => break Err(error),
        }
        if stopping {
            break Ok(());
        }
        if !batch.is_empty()
            && (batch.len() == BATCH_LIMIT || last_send.elapsed() >= BATCH_INTERVAL)
        {
            publish(
                output,
                dropped,
                std::mem::replace(&mut batch, Vec::with_capacity(BATCH_LIMIT)),
            );
            on_publish();
            last_send = Instant::now();
        }
    };
    let _ = clear_break_if_active(port, break_until);
    if !batch.is_empty() {
        publish(output, dropped, batch);
    }
    result
}

fn clear_break_if_active(port: &mut dyn SerialPort, active: Option<Instant>) -> Option<Instant> {
    if active.is_some() {
        let _ = port.clear_break();
    }
    None
}

fn publish(output: &SyncSender<Vec<u8>>, dropped: &AtomicUsize, batch: Vec<u8>) {
    if let Err(TrySendError::Full(batch)) = output.try_send(batch) {
        dropped.fetch_add(batch.len(), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_config_formats_classic_framing_labels() {
        assert_eq!(SerialConfig::default().framing_short(), "8N1");
        assert_eq!(
            SerialConfig {
                baud: 921_600,
                data_bits: DataBits::Seven,
                parity: Parity::Even,
                stop_bits: StopBits::Two,
                flow_control: FlowControl::Hardware,
            }
            .framing_short(),
            "7E2 RTS/CTS"
        );
        assert_eq!(
            SerialConfig {
                flow_control: FlowControl::Software,
                ..Default::default()
            }
            .framing_short(),
            "8N1 XON"
        );
    }

    #[test]
    fn fast_uart_input_remains_bounded_when_the_ui_stops_reading() {
        let (output, input) = mpsc::sync_channel(QUEUE_DEPTH);
        let dropped = AtomicUsize::new(0);
        for _ in 0..128 {
            publish(&output, &dropped, vec![b'a'; BATCH_LIMIT]);
        }
        assert_eq!(
            input.try_iter().map(|batch| batch.len()).sum::<usize>(),
            QUEUE_DEPTH * BATCH_LIMIT
        );
        assert_eq!(dropped.load(Ordering::Relaxed), QUEUE_DEPTH * BATCH_LIMIT);
    }

    #[cfg(unix)]
    #[test]
    fn serial_worker_receives_from_a_pseudo_terminal_and_stops() {
        use std::io::Write;

        let (mut peer, mut tty) = serialport::TTYPort::pair().unwrap();
        tty.set_timeout(READ_TIMEOUT).unwrap();
        let (output, data) = mpsc::sync_channel(2);
        let (_commands, input) = mpsc::sync_channel(2);
        let (events, _status) = mpsc::channel();
        let stop = AtomicBool::new(false);
        let dropped = AtomicUsize::new(0);
        thread::scope(|scope| {
            let worker = scope.spawn(|| {
                stream(
                    &mut tty,
                    input,
                    &output,
                    &events,
                    &stop,
                    &dropped,
                    |_| {},
                    || {},
                )
            });
            peer.write_all("ProbeX UART 中文\n".as_bytes()).unwrap();
            let result = data.recv_timeout(Duration::from_secs(1));
            stop.store(true, Ordering::Release);
            worker.join().unwrap().unwrap();
            assert_eq!(result.unwrap(), "ProbeX UART 中文\n".as_bytes());
        });
    }

    #[cfg(unix)]
    #[test]
    fn serial_worker_bridges_bidirectional_bytes_over_local_pty() {
        use std::io::{Read, Write};

        let (mut target_end, mut host_uart) = serialport::TTYPort::pair().unwrap();
        host_uart.set_timeout(READ_TIMEOUT).unwrap();
        target_end.set_timeout(Duration::from_secs(1)).unwrap();

        let (output, data) = mpsc::sync_channel(8);
        let (commands, input) = mpsc::sync_channel(8);
        let (events, status) = mpsc::channel();
        let stop = AtomicBool::new(false);
        let dropped = AtomicUsize::new(0);

        thread::scope(|scope| {
            let worker = scope.spawn(|| {
                stream(
                    &mut host_uart,
                    input,
                    &output,
                    &events,
                    &stop,
                    &dropped,
                    |_| {},
                    || {},
                )
            });
            commands.send(Command::OpenPty).unwrap();
            let pty_path = loop {
                match status.recv_timeout(Duration::from_secs(2)).unwrap() {
                    Status::Pty(path) if !path.is_empty() => break path,
                    _ => {}
                }
            };

            let mut client = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&pty_path)
                .unwrap();

            // Target -> Host UART -> UI buffer AND local PTY termios client
            target_end.write_all(b"target-hello\r\n").unwrap();
            let mut from_pty = [0u8; 14];
            client.read_exact(&mut from_pty).unwrap();
            assert_eq!(&from_pty, b"target-hello\r\n");
            assert_eq!(
                data.recv_timeout(Duration::from_secs(1)).unwrap(),
                b"target-hello\r\n"
            );

            // Local PTY termios client -> Host UART -> Target
            client.write_all(b"help\r").unwrap();
            client.flush().unwrap();
            let mut from_target = [0u8; 5];
            target_end.read_exact(&mut from_target).unwrap();
            assert_eq!(&from_target, b"help\r");

            // UI write while PTY owns input reports ownership error without breaking bridge
            commands.send(Command::Write(b"blocked".to_vec())).unwrap();
            let err = loop {
                if let Status::Error(msg) = status.recv_timeout(Duration::from_secs(1)).unwrap() {
                    break msg;
                }
            };
            assert!(
                err.contains("External UART endpoint owns input"),
                "got {err}"
            );

            commands.send(Command::ClosePty).unwrap();
            stop.store(true, Ordering::Release);
            worker.join().unwrap().unwrap();
        });
    }
}
