// SPDX-License-Identifier: BSD-3-Clause

use super::super::*;
use crate::{
    app::async_ops::Operation,
    task_manager::{CancelToken, TaskKind},
};
use probex_runtime::TargetSession;
use probex_symbols::svd::{
    FieldAccess, ModifiedWriteValues, ReadAction, ResolvedRegister, SvdDevice,
};

use super::inspector::{
    faults::{
        CortexMFaults, FaultSnapshot, RiscvFaults, CORTEX_SCB_FAULT_BASE, CORTEX_SCB_FAULT_BYTES,
    },
    Readout, WritePlan,
};

pub(super) const MEMORY_LIMIT: u32 = 64 * 1024;

pub(super) enum Inspect {
    Memory(Range),
    Registers(Vec<(String, ResolvedRegister)>),
    Write(WritePlan),
    CortexMFaults,
    RiscvFaults,
}

pub(super) fn register_width(register: &ResolvedRegister) -> Result<usize, String> {
    if !matches!(register.size_bits, 8 | 16 | 32) {
        return Err("Only 8-, 16- and 32-bit registers are supported".into());
    }
    let width = usize::from(register.size_bits / 8);
    if !register.address.is_multiple_of(width as u64)
        || matches!(
            register.access,
            FieldAccess::WriteOnly | FieldAccess::WriteOnce
        )
        || register.read_action != ReadAction::None
        || register
            .fields
            .iter()
            .any(|field| field.read_action != ReadAction::None)
    {
        return Err("Register is unaligned, write-only or has read side effects".into());
    }
    Ok(width)
}

pub(super) fn register_editable(register: &ResolvedRegister) -> bool {
    let unsafe_rule = |rule| {
        matches!(
            rule,
            ModifiedWriteValues::Clear | ModifiedWriteValues::Set | ModifiedWriteValues::Modify
        )
    };
    register_width(register).is_ok()
        && register.access == FieldAccess::ReadWrite
        && !register.has_write_constraint
        && !unsafe_rule(register.modified_write_values)
        && register.fields.iter().all(|field| {
            !unsafe_rule(field.modified_write_values)
                && !matches!(
                    field.access,
                    FieldAccess::WriteOnce | FieldAccess::ReadWriteOnce | FieldAccess::WriteOnly
                )
        })
}

pub(super) fn field_write(
    device: &SvdDevice,
    register: &ResolvedRegister,
    before: u32,
    edits: &[(String, u32)],
) -> Result<u32, String> {
    if !register_editable(register) || edits.is_empty() {
        return Err("Register does not support a safe read-modify-write".into());
    }
    device
        .apply_field_writes(register, before, edits)
        .map_err(format_error)
}

pub(super) fn changed_bytes(previous: &[u8], current: &[u8]) -> Vec<usize> {
    previous
        .iter()
        .zip(current)
        .enumerate()
        .filter_map(|(index, (before, after))| (before != after).then_some(index))
        .collect()
}

pub(super) fn value_from(bytes: &[u8]) -> u32 {
    let mut word = [0u8; 4];
    word[..bytes.len()].copy_from_slice(bytes);
    u32::from_le_bytes(word)
}

fn execute(
    connection: &TargetSession,
    request: Inspect,
    cancel: &CancelToken,
) -> Result<Readout, String> {
    match request {
        Inspect::Memory(range) => {
            let mut bytes = Vec::with_capacity(range.size as usize);
            for offset in (0..range.size).step_by(4096) {
                cancel.check()?;
                let length = (range.size - offset).min(4096);
                let chunk = connection
                    .read_memory(range.start + offset, length)
                    .map_err(format_error)?;
                if chunk.len() != length as usize {
                    return Err("Incomplete memory snapshot".into());
                }
                bytes.extend(chunk);
            }
            Ok(Readout::Memory(range.start, bytes))
        }
        Inspect::Registers(registers) => {
            let mut values = Vec::new();
            for (path, register) in registers {
                cancel.check()?;
                let width = register_width(&register)?;
                let bytes = connection
                    .read_register(
                        u32::try_from(register.address).map_err(format_error)?,
                        width as u8,
                    )
                    .map_err(format_error)?;
                if bytes.len() != width {
                    return Err("Incomplete register read".into());
                }
                values.push((path, value_from(&bytes)));
            }
            Ok(Readout::Registers(values))
        }
        Inspect::Write(plan) => {
            let (address, width) = plan.region();
            cancel.check()?;
            let read = || {
                if plan.is_register() {
                    connection.read_register(address, width as u8)
                } else {
                    connection.read_memory(address, width as u32)
                }
                .map_err(format_error)
            };
            let before = read()?;
            if before != plan.before().to_le_bytes()[..width] {
                return Err(
                    "Target value changed since the preview. Refresh and confirm again.".into(),
                );
            }
            let requested = plan.compute()?;
            cancel.check()?;
            connection
                .write_register(address, &requested.to_le_bytes()[..width])
                .map_err(format_error)?;
            let readback = read()?;
            if readback.len() != width {
                return Err("Incomplete write verification".into());
            }
            if let WritePlan::Field { path, edits, .. } = plan {
                // Sticky fields and live hardware may change after the bus write.
                Ok(Readout::WrittenFields {
                    path,
                    edits,
                    value: value_from(&readback),
                })
            } else if readback == requested.to_le_bytes()[..width] {
                Ok(Readout::Word(address, readback))
            } else {
                Err("Memory verification did not match the requested word".into())
            }
        }
        Inspect::CortexMFaults => {
            cancel.check()?;
            let bytes = connection
                .read_memory(CORTEX_SCB_FAULT_BASE, CORTEX_SCB_FAULT_BYTES)
                .map_err(format_error)?;
            if bytes.len() != CORTEX_SCB_FAULT_BYTES as usize {
                return Err("Incomplete Cortex-M SCB fault readout".into());
            }
            let word = |index: usize| value_from(&bytes[index * 4..index * 4 + 4]);
            Ok(Readout::Faults(FaultSnapshot::CortexM(CortexMFaults {
                cfsr: word(0),
                hfsr: word(1),
                dfsr: word(2),
                mmfar: word(3),
                bfar: word(4),
                afsr: word(5),
            })))
        }
        Inspect::RiscvFaults => {
            cancel.check()?;
            let xlen = connection.riscv_xlen().map_err(format_error)?;
            cancel.check()?;
            let regs = connection
                .read_riscv_registers(&["mcause", "mepc", "mtval", "mstatus", "dcsr"])
                .map_err(format_error)?;
            let find = |name: &str| {
                regs.iter()
                    .find_map(|(key, value)| (key == name).then_some(*value))
                    .unwrap_or(0)
            };
            Ok(Readout::Faults(FaultSnapshot::Riscv(RiscvFaults {
                xlen,
                mcause: find("mcause"),
                mepc: find("mepc"),
                mtval: find("mtval"),
                mstatus: find("mstatus"),
                dcsr: find("dcsr"),
            })))
        }
    }
}

impl App {
    pub(super) fn inspector_route(&self) -> Option<(Link, u32, u8, u8)> {
        let (link, _) = self.gdb_connection()?;
        Some((
            link,
            self.gdb_hart.unwrap_or(0),
            self.gdb_arm.ap,
            self.gdb_arm.bypass_ir_bits,
        ))
    }

    pub(super) fn inspect_request(&mut self, request: Inspect) {
        if self.pending || self.busy() || self.async_ops.in_flight(Operation::InspectorRead) {
            return;
        }
        if matches!(request, Inspect::Write(_))
            && self.runtime.is_daemon()
            && !self.mission.approvals_allowed()
        {
            self.error = Some(
                self.prefs
                    .language
                    .t(
                        "Verify the external Daemon before writing.",
                        "写入前请核验外部 Daemon。",
                    )
                    .into(),
            );
            return;
        }
        let Some((link, clock)) = self.gdb_connection() else {
            self.error = Some(
                self.prefs
                    .language
                    .t(
                        "Select a target, probe and supported debug interface.",
                        "请选择目标、探针和受支持的调试接口。",
                    )
                    .into(),
            );
            return;
        };
        if (link == Link::ArmSwd && !self.gdb_arm.swd_targets.trim().is_empty())
            || (link == Link::ArmJtag && !self.gdb_arm.jtag_ir.trim().is_empty())
        {
            self.error = Some(self.prefs.language.t(
                "Inspector does not support an explicit SWD TARGETSEL map or JTAG TAP chain.",
                "在线检视暂不支持指定 SWD TARGETSEL 映射或完整 JTAG TAP 链。").into());
            return;
        }
        let wch_target = self
            .gdb_board()
            .as_deref()
            .and_then(probex_proto::WchTarget::from_board);
        let route = self.inspector_route();
        let bypass_ir = self.gdb_arm.bypass_ir_bits;
        let hart = self.gdb_hart.unwrap_or(0);
        let ap = self.gdb_arm.ap;
        let Some((id, cancel)) = self.begin_probe_task(TaskKind::Inspector, "Inspect target", true)
        else {
            return;
        };
        let revision = self.inspector.revision;
        let probe = self.selected.clone();
        let runtime = self.runtime.clone();
        self.inspector.task = Some(id);
        self.run_async(
            Operation::InspectorRead,
            move || {
                cancel.check()?;
                let target = runtime
                    .open_target_checked(
                        &probe,
                        link.target_link(ap, bypass_ir, hart),
                        clock,
                        wch_target,
                    )
                    .map_err(format_error)?;
                let result = execute(&target, request, &cancel)?;
                // A detach error cannot undo a write already read back from the target.
                let actual = target
                    .wch_link()
                    .map(|wch| format!("{} · {} Hz · {wch}", link.label(), target.clock_hz()));
                Ok((result, target.finish().map_err(format_error), actual))
            },
            move |app, result| {
                app.inspector.task = None;
                let current = app.inspector.revision == revision && app.inspector_route() == route;
                let result = result.map(|(readout, release, actual)| {
                    if current {
                        app.inspector.last_wch = actual;
                    }
                    (readout, release)
                });
                let outcome = app.inspector.apply_completed(current, result);
                if current {
                    if let Err(error) = &outcome {
                        app.error = Some(error.clone());
                    }
                }
                app.finish_task(Some(id), outcome);
            },
        );
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn memory_diff_highlights_only_changed_bytes() {
        assert_eq!(changed_bytes(&[1, 2, 3, 5], &[1, 20, 3, 4]), [1, 3]);
        assert!(changed_bytes(&[], &[1]).is_empty());
    }

    pub(in crate::app::pages) const SVD: &str = r#"<device><name>Test</name><peripherals><peripheral><name>GPIO</name><baseAddress>0x40000000</baseAddress><registers><register><name>STATUS</name><addressOffset>0</addressOffset><size>32</size><access>read-write</access><fields>
        <field><name>MODE</name><bitOffset>0</bitOffset><bitWidth>2</bitWidth></field>
        <field><name>FLAG</name><bitOffset>7</bitOffset><bitWidth>1</bitWidth><modifiedWriteValues>oneToClear</modifiedWriteValues></field>
        <field><name>ID</name><bitOffset>12</bitOffset><bitWidth>1</bitWidth><access>read-only</access></field>
        </fields></register></registers></peripheral></peripherals></device>"#;

    #[test]
    fn inspector_rejects_declared_write_constraints() {
        for tag in ["register", "field"] {
            let xml = SVD.replacen(
                &format!("</{tag}>"),
                &format!(
                    "<writeConstraint><writeAsRead>true</writeAsRead></writeConstraint></{tag}>"
                ),
                1,
            );
            let device = SvdDevice::parse(&xml).unwrap();
            let register = device.resolve_register("GPIO.STATUS").unwrap();
            assert!(field_write(&device, &register, 0, &[("MODE".into(), 1)]).is_err());
        }
    }

    #[test]
    fn svd_field_write_preserves_w1c_sibling_bits_and_rejects_readonly() {
        let device = SvdDevice::parse(SVD).unwrap();
        let register = device.resolve_register("GPIO.STATUS").unwrap();
        assert_eq!(
            field_write(&device, &register, 0x1080, &[("MODE".into(), 2)]).unwrap(),
            0x1002
        );
        assert!(field_write(&device, &register, 0x1080, &[("ID".into(), 0)]).is_err());
    }
}
