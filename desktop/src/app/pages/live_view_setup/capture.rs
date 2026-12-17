// SPDX-License-Identifier: BSD-3-Clause

use super::*;
use crate::task_manager::CancelToken;
use probex_core::{ArmPeriodicDumpResult, ArmPeriodicRegion};
use probex_core::{RegionDumpRequest, RegionFrame, SampleRegion};
use probex_runtime::RuntimeClient;

pub(super) struct CapturePlan {
    regions: Vec<ArmPeriodicRegion>,
    decoders: Vec<(Location, usize)>,
}

impl CapturePlan {
    pub(super) fn new(variables: &[Variable]) -> Result<Self, String> {
        let mut regions = Vec::new();
        let mut decoders = Vec::new();
        let mut offset = 0;
        for variable in variables {
            let location = variable.location;
            let (start, end) = location.words();
            let address = u32::try_from(start).map_err(format_error)?;
            if end <= start || end > u64::from(u32::MAX) + 1 {
                return Err(format!(
                    "{} lies outside the 32-bit address space",
                    variable.name
                ));
            }
            let size = (end - start) as u16;
            regions.push(ArmPeriodicRegion {
                address,
                bytes: size,
            });
            decoders.push((location, offset + (location.address - start) as usize));
            offset += usize::from(size);
        }
        Ok(Self { regions, decoders })
    }

    fn sample(&self, time_ms: f64, data: &[u8]) -> ViewSample {
        let values = self
            .decoders
            .iter()
            .map(|(location, offset)| {
                location
                    .decode(data.get(*offset..)?)
                    .filter(|value| value.is_finite())
            })
            .collect();
        ViewSample { time_ms, values }
    }

    fn decode<'a>(
        &self,
        start_ms: f64,
        hz: u32,
        entries: impl IntoIterator<Item = (u64, &'a [u8])>,
    ) -> Result<Vec<ViewSample>, String> {
        if hz == 0 {
            return Err("Invalid periodic capture timer".into());
        }
        let mut elapsed = 0u64;
        let mut previous = None;
        let samples = entries
            .into_iter()
            .map(|(cycles, data)| {
                if let Some(last) = previous.replace(cycles) {
                    let increment = match (u32::try_from(last), u32::try_from(cycles)) {
                        (Ok(last), Ok(next)) => u64::from(next.wrapping_sub(last)),
                        _ => cycles.wrapping_sub(last),
                    };
                    elapsed = elapsed.saturating_add(increment);
                }
                self.sample(start_ms + elapsed as f64 * 1000. / f64::from(hz), data)
            })
            .collect::<Vec<_>>();
        if samples.is_empty() {
            return Err("Probe returned no samples".into());
        }
        Ok(samples)
    }

    fn batch(&self, start_ms: f64, dump: ArmPeriodicDumpResult) -> Result<Vec<ViewSample>, String> {
        self.decode(
            start_ms,
            dump.timer_hz,
            dump.samples
                .iter()
                .map(|entry| (entry.cycles, entry.data.as_slice())),
        )
    }

    fn riscv_batch(
        &self,
        start_ms: f64,
        frames: &[RegionFrame],
    ) -> Result<Vec<ViewSample>, String> {
        let hz = frames.first().map_or(0, |frame| frame.probe_cpu_hz);
        if frames.iter().any(|frame| frame.probe_cpu_hz != hz) {
            return Err("RISC-V timer frequency changed during capture".into());
        }
        self.decode(
            start_ms,
            hz,
            frames
                .iter()
                .flat_map(|frame| &frame.sets)
                .map(|entry| (entry.cycles, entry.bytes.as_slice())),
        )
    }
}

pub(super) struct CaptureConfig {
    pub(super) runtime: RuntimeClient,
    pub(super) probe: String,
    pub(super) wch_target: Option<probex_proto::WchTarget>,
    pub(super) clock: u32,
    pub(super) core: u32,
    pub(super) bypass_ir_bits: u8,
    pub(super) link: Link,
    pub(super) method: Method,
    pub(super) period_us: u32,
    pub(super) plan: CapturePlan,
}

impl CaptureConfig {
    pub(super) fn capture(
        self,
        cancel: CancelToken,
        mut send: impl FnMut(Vec<ViewSample>) -> Result<(), String>,
    ) -> Result<(), String> {
        cancel.check()?;
        let ap = if self.link.is_arm() {
            u8::try_from(self.core).map_err(|_| "Invalid MEM-AP")?
        } else {
            0
        };
        let link = self.link.target_link(ap, self.bypass_ir_bits, self.core);
        let target = self
            .runtime
            .open_target_checked(&self.probe, link, self.clock, self.wch_target)
            .map_err(format_error)?;
        let session = target.id();
        let clock = target.clock_hz();
        let riscv = matches!(self.link, Link::Riscv(_));
        let started = Instant::now();
        let period = Duration::from_micros(u64::from(self.period_us));
        let result = (|| {
            let mut next = Duration::ZERO;
            let mut next_timestamp: f64 = 0.;
            while !cancel.is_cancelled() {
                let elapsed = started.elapsed();
                if elapsed < next {
                    thread::park_timeout((next - elapsed).min(Duration::from_millis(10)));
                    continue;
                }
                let mark = (elapsed.as_secs_f64() * 1000.).max(next_timestamp);
                let samples = if self.method == Method::Firmware {
                    let period = self.period_us;
                    let count = (150_000 / period).clamp(1, 64) as u16;
                    if riscv {
                        let regions = self
                            .plan
                            .regions
                            .iter()
                            .map(|region| SampleRegion {
                                address: u64::from(region.address),
                                length: u32::from(region.bytes),
                                access_size: 4,
                            })
                            .collect();
                        let request = RegionDumpRequest {
                            regions,
                            period_us: period,
                            sample_count: u32::from(count),
                            samples_per_frame: 0,
                        };
                        let frames = self
                            .runtime
                            .sample_regions(session, request)
                            .map_err(format_error)?;
                        self.plan.riscv_batch(mark, &frames)?
                    } else {
                        let dump = self
                            .runtime
                            .arm_periodic_dump(
                                session,
                                clock,
                                ap,
                                self.plan.regions.clone(),
                                count,
                                period,
                            )
                            .map_err(format_error)?;
                        self.plan.batch(mark, dump)?
                    }
                } else {
                    let mut data = Vec::new();
                    for region in &self.plan.regions {
                        cancel.check()?;
                        let bytes = target
                            .read_memory(region.address, u32::from(region.bytes))
                            .map_err(format_error)?;
                        data.extend(bytes);
                    }
                    vec![self.plan.sample(mark, &data)]
                };
                // The first firmware sample is immediate, including in a one-sample batch.
                next = elapsed + period * samples.len() as u32;
                if let Some(last) = samples.last() {
                    next_timestamp = last.time_ms + period.as_secs_f64() * 1000.;
                }
                if cancel.is_cancelled() {
                    break;
                }
                send(samples)?;
            }
            Ok(())
        })();
        let release = target.finish().map_err(format_error);
        result.and(release)
    }
}

pub(super) fn capture_csv(variables: &[Variable], samples: &VecDeque<ViewSample>) -> String {
    use std::fmt::Write as _;
    let mut csv = "time_ms".to_owned();
    for variable in variables {
        let _ = write!(csv, ",\"{}\"", variable.name.replace('"', "\"\""));
    }
    csv.push('\n');
    for sample in samples {
        let _ = write!(csv, "{:.6}", sample.time_ms);
        for value in &sample.values {
            csv.push(',');
            if let Some(value) = value {
                let _ = write!(csv, "{value}");
            }
        }
        csv.push('\n');
    }
    csv
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task_manager::TaskKind;
    use probex_core::ArmPeriodicSample;

    #[test]
    fn riscv_region_dump_samples_decode_and_handle_cycle_wraparound() {
        use probex_core::RegionSet;
        let plan = CapturePlan::new(&[Variable {
            name: "test".into(),
            expression: false,
            location: Location {
                address: 0x80000000,
                scalar: Scalar::U32,
                bit_offset: None,
                bit_width: None,
            },
        }])
        .unwrap();
        let frames = [RegionFrame {
            sequence: 1,
            next_sample: 2,
            probe_cpu_hz: 1000,
            region_count: 1,
            late: false,
            sample_bytes: 4,
            sets: vec![
                RegionSet {
                    cycles: u64::from(u32::MAX),
                    bytes: 3u32.to_le_bytes().to_vec(),
                },
                RegionSet {
                    cycles: 1,
                    bytes: 9u32.to_le_bytes().to_vec(),
                },
            ],
        }];
        let samples = plan.riscv_batch(5., &frames).unwrap();
        assert_eq!(
            samples[1],
            ViewSample {
                time_ms: 7.,
                values: vec![Some(9.)]
            }
        );
    }

    #[test]
    fn immediately_returned_firmware_batches_still_observe_the_selected_rate() {
        let variable = Variable {
            name: "value".into(),
            expression: false,
            location: Location {
                address: 0,
                scalar: Scalar::U32,
                bit_offset: None,
                bit_width: None,
            },
        };
        let runtime = RuntimeClient::with_responder(|req, _| match req {
            IpcRequest::Attach { config, .. } => IpcResponse::Opened {
                opened: probex_proto::SessionOpened {
                    wch: None,
                    session: probex_proto::SessionId(1),
                    transport: config.transport.0,
                    clock_hz: config.clock_hz,
                },
            },
            IpcRequest::DaemonRpc { operation, .. } if operation == "sample_regions" => {
                IpcResponse::Json {
                    value: serde_json::to_value(vec![RegionFrame {
                        sequence: 0,
                        next_sample: 1,
                        probe_cpu_hz: 1000,
                        region_count: 1,
                        late: false,
                        sample_bytes: 4,
                        sets: vec![probex_core::RegionSet {
                            cycles: 0,
                            bytes: vec![0; 4],
                        }],
                    }])
                    .unwrap(),
                }
            }
            IpcRequest::Detach { .. } => IpcResponse::Ok,
            req => panic!("Unexpected request {req:?}"),
        });
        let config = CaptureConfig {
            bypass_ir_bits: 0,
            runtime,
            probe: "test".into(),
            wch_target: None,
            clock: 1_000_000,
            core: 0,
            link: Link::Riscv(TransportType::Jtag4Wire),
            method: Method::Firmware,
            period_us: 250_000,
            plan: CapturePlan::new(&[variable]).unwrap(),
        };
        let (_, cancel) = crate::task_manager::ProbeTaskManager::default()
            .begin_probe("test", TaskKind::DirectWatch, "test", true)
            .unwrap();
        let start = Instant::now();
        let mut marks = Vec::new();
        config
            .capture(cancel.clone(), |samples| {
                marks.push(samples[0].time_ms);
                if marks.len() == 2 {
                    cancel.request_cancel();
                }
                Ok(())
            })
            .unwrap();
        assert!(marks[1] - marks[0] >= 250.);
        assert!(start.elapsed() >= Duration::from_millis(250));
    }

    #[test]
    fn converts_timestamped_periodic_samples_and_exports_csv() {
        let variables = [Variable {
            name: "a,\"b".into(),
            expression: false,
            location: Location {
                address: 0x2000_0001,
                scalar: Scalar::U8,
                bit_offset: None,
                bit_width: None,
            },
        }];
        let plan = CapturePlan::new(&variables).unwrap();
        let samples = plan
            .batch(
                3.,
                ArmPeriodicDumpResult {
                    timer_hz: 1000,
                    sample_bytes: 4,
                    completed: 2,
                    frame_count: 1,
                    deadline_origin_cycles: None,
                    samples: vec![
                        ArmPeriodicSample {
                            cycles: 4,
                            data: vec![0, 7, 0, 0],
                        },
                        ArmPeriodicSample {
                            cycles: 6,
                            data: vec![0, 9, 0, 0],
                        },
                    ],
                },
            )
            .unwrap();
        assert_eq!(
            samples[1],
            ViewSample {
                time_ms: 5.,
                values: vec![Some(9.)]
            }
        );
        assert_eq!(
            capture_csv(&variables, &samples.into()),
            "time_ms,\"a,\"\"b\"\n3.000000,7\n5.000000,9\n"
        );
    }
}
