// SPDX-License-Identifier: BSD-3-Clause

use crate::app::Language;

pub(crate) const CORTEX_SCB_FAULT_BASE: u32 = 0xE000_ED28;
pub(crate) const CORTEX_SCB_FAULT_BYTES: u32 = 24;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FaultArch {
    #[default]
    CortexM,
    Riscv,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CortexMFaults {
    pub cfsr: u32,
    pub hfsr: u32,
    pub dfsr: u32,
    pub mmfar: u32,
    pub bfar: u32,
    pub afsr: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RiscvFaults {
    pub xlen: u8,
    pub mcause: u64,
    pub mepc: u64,
    pub mtval: u64,
    pub mstatus: u64,
    pub dcsr: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FaultSnapshot {
    CortexM(CortexMFaults),
    Riscv(RiscvFaults),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FaultFinding {
    pub register: &'static str,
    pub code: String,
    pub summary: String,
    pub hint: String,
    pub critical: bool,
}

#[allow(clippy::too_many_arguments)]
fn push_finding(
    out: &mut Vec<FaultFinding>,
    l: Language,
    register: &'static str,
    code: &str,
    en: &'static str,
    zh: &'static str,
    hint_en: &'static str,
    hint_zh: &'static str,
    critical: bool,
) {
    out.push(FaultFinding {
        register,
        code: code.to_owned(),
        summary: l.t(en, zh).to_owned(),
        hint: l.t(hint_en, hint_zh).to_owned(),
        critical,
    });
}

pub(crate) fn decode_cortex_m(regs: CortexMFaults, l: Language) -> Vec<FaultFinding> {
    let mut out = Vec::new();

    if regs.hfsr & (1 << 30) != 0 {
        push_finding(
            &mut out,
            l,
            "HFSR",
            "FORCED",
            "Escalated HardFault from a disabled or lower-priority configurable fault.",
            "由未启用或低优先级的可配置异常升级而成的 HardFault。",
            "Inspect active CFSR MemManage / BusFault / UsageFault bits below.",
            "重点查看下方 CFSR 中置位的 MemManage / BusFault / UsageFault 标志。",
            true,
        );
    }
    if regs.hfsr & (1 << 1) != 0 {
        push_finding(
            &mut out,
            l,
            "HFSR",
            "VECTTBL",
            "Bus error while reading the exception vector table.",
            "读取中断向量表时发生总线错误。",
            "Check VTOR alignment, Flash mapping and vector table contents.",
            "检查 VTOR 对齐、Flash 映射及向量表内容。",
            true,
        );
    }
    if regs.hfsr & (1 << 31) != 0 {
        push_finding(
            &mut out,
            l,
            "HFSR",
            "DEBUGEVT",
            "HardFault caused by a debug event (e.g. BKPT while halting debug disabled).",
            "调试事件触发的 HardFault（例如调试未使能时执行 BKPT）。",
            "Check DFSR and stray semihosting or BKPT instructions.",
            "检查 DFSR 以及代码中残留的 semihosting 或 BKPT 指令。",
            true,
        );
    }

    let mmfsr = regs.cfsr & 0xFF;
    for (bit, name, en, zh, hint_en, hint_zh) in [
        (
            0,
            "IACCVIOL",
            "Instruction access violation (MPU / Execute-Never region).",
            "取指访问违例（触发 MPU 或不可执行区域保护）。",
            "Check stacked PC and MPU execute permissions.",
            "检查压栈 PC 及对应内存区域的 MPU 可执行权限。",
        ),
        (
            1,
            "DACCVIOL",
            "Data access violation (MPU / invalid memory permissions).",
            "数据访问违例（触发 MPU 或非法读写权限）。",
            "Check MMFAR (if MMARVALID) for the faulting data address.",
            "若 MMARVALID 置位，查看 MMFAR 定位出错的数据地址。",
        ),
        (
            3,
            "MUNSTKERR",
            "MemManage fault while unstacking on exception return.",
            "异常返回出栈时发生 MemManage 异常。",
            "Check MSP/PSP stack bounds and corruption.",
            "检查 MSP/PSP 栈指针越界或栈破坏。",
        ),
        (
            4,
            "MSTKERR",
            "MemManage fault while stacking on exception entry.",
            "异常进入压栈时发生 MemManage 异常。",
            "Likely stack overflow into an MPU guard or unmapped RAM.",
            "常见原因为栈溢出至 MPU 保护页或未映射 RAM。",
        ),
        (
            5,
            "MLSPERR",
            "MemManage fault during floating-point lazy state preservation.",
            "浮点惰性保存上下文时发生 MemManage 异常。",
            "Verify FPU stack headroom and MPU region sizing.",
            "检查 FPU 栈余量及 MPU 区域范围。",
        ),
    ] {
        if mmfsr & (1 << bit) != 0 {
            push_finding(
                &mut out,
                l,
                "CFSR.MMFSR",
                name,
                en,
                zh,
                hint_en,
                hint_zh,
                true,
            );
        }
    }
    if mmfsr & (1 << 7) != 0 {
        out.push(FaultFinding {
            register: "MMFAR",
            code: format!("{:#010X}", regs.mmfar),
            summary: l
                .t(
                    "MMARVALID: MMFAR holds the exact MemManage faulting address.",
                    "MMARVALID 有效：MMFAR 保存了触发 MemManage 异常的精确地址。",
                )
                .to_owned(),
            hint: l
                .t(
                    "Inspect this address in Memory or verify MPU regions.",
                    "可在「内存」页查看该地址或核对 MPU 分区配置。",
                )
                .to_owned(),
            critical: true,
        });
    }

    let bfsr = (regs.cfsr >> 8) & 0xFF;
    for (bit, name, en, zh, hint_en, hint_zh) in [
        (
            0,
            "IBUSERR",
            "Instruction prefetch bus error.",
            "指令预取总线错误。",
            "Check Flash/XPI wait states, clock setup or jump target.",
            "检查 Flash/XPI 等待周期、时钟配置或非法跳转目标。",
        ),
        (
            1,
            "PRECISERR",
            "Precise data bus error (faulting instruction matches stacked PC).",
            "精确数据总线错误（出错指令与压栈 PC 一致）。",
            "Read BFAR (when BFARVALID=1) and check peripheral clock/power gate.",
            "结合 BFAR（BFARVALID=1 时）排查外设时钟未使能或越界地址。",
        ),
        (
            2,
            "IMPRECISERR",
            "Imprecise asynchronous data bus error (buffered write).",
            "非精确数据总线错误（通常来自写缓冲异步回错）。",
            "Disable write buffering (ACTLR.DISDEFWBUF) temporarily to capture a precise fault.",
            "可临时关闭写缓冲（ACTLR.DISDEFWBUF）以转为精确总线错误定位。",
        ),
        (
            3,
            "UNSTKERR",
            "Bus error while unstacking on exception return.",
            "异常返回出栈时发生总线错误。",
            "Inspect stack pointer validity and external RAM timing.",
            "检查栈指针合法性或外置 RAM 时序。",
        ),
        (
            4,
            "STKERR",
            "Bus error while stacking on exception entry.",
            "异常进入压栈时发生总线错误。",
            "Likely stack overflow past SRAM bounds.",
            "常见原因为栈溢出超出 SRAM 边界。",
        ),
        (
            5,
            "LSPERR",
            "Bus error during floating-point lazy state preservation.",
            "浮点惰性保存上下文时发生总线错误。",
            "Check stack headroom when using FPU in ISRs.",
            "检查中断使用 FPU 时的栈余量。",
        ),
    ] {
        if bfsr & (1 << bit) != 0 {
            push_finding(
                &mut out,
                l,
                "CFSR.BFSR",
                name,
                en,
                zh,
                hint_en,
                hint_zh,
                true,
            );
        }
    }
    if bfsr & (1 << 7) != 0 {
        out.push(FaultFinding {
            register: "BFAR",
            code: format!("{:#010X}", regs.bfar),
            summary: l
                .t(
                    "BFARVALID: BFAR holds the exact BusFault faulting address.",
                    "BFARVALID 有效：BFAR 保存了触发 BusFault 的精确地址。",
                )
                .to_owned(),
            hint: l
                .t(
                    "Verify peripheral clock enable, alignment and address decode.",
                    "核对该地址所属外设时钟是否开启、地址对齐及映射范围。",
                )
                .to_owned(),
            critical: true,
        });
    }

    let ufsr = (regs.cfsr >> 16) & 0xFFFF;
    for (bit, name, en, zh, hint_en, hint_zh) in [
        (
            0,
            "UNDEFINSTR",
            "Undefined instruction executed.",
            "执行了未定义指令。",
            "Check corrupted code pointer, wrong Thumb bit or bad Flash image.",
            "检查函数指针破坏、Thumb 位缺失或镜像烧录异常。",
        ),
        (
            1,
            "INVSTATE",
            "Invalid EPSR state (e.g. cleared Thumb bit on branch).",
            "非法 EPSR 状态（常见为跳转目标缺少 Thumb LSB=1）。",
            "Verify function pointer / vector table entry has bit 0 set.",
            "检查函数指针或向量表入口最低位（bit 0）是否为 1。",
        ),
        (
            2,
            "INVPC",
            "Invalid EXC_RETURN value loaded into PC on exception return.",
            "异常返回时向 PC 加载了非法的 EXC_RETURN。",
            "Inspect stack frame corruption around LR / EXC_RETURN.",
            "排查 LR / EXC_RETURN 附近栈帧被覆盖问题。",
        ),
        (
            3,
            "NOCP",
            "Coprocessor access fault (e.g. FPU used while CPACR disabled).",
            "协处理器访问异常（常见为未在 CPACR 开启 FPU 却执行浮点指令）。",
            "Enable CP10/CP11 in SCB->CPACR before executing FPU instructions.",
            "在执行浮点指令前先在 SCB->CPACR 使能 CP10/CP11。",
        ),
        (
            4,
            "STKOF",
            "Armv8-M hardware stack limit overflow (MSPLIM / PSPLIM).",
            "Armv8-M 硬件栈边界溢出（触及 MSPLIM / PSPLIM）。",
            "Increase thread or ISR stack size or inspect deep recursion.",
            "增大任务/中断栈空间或排查深度递归。",
        ),
        (
            8,
            "UNALIGNED",
            "Unaligned memory access with CCR.UNALIGN_TRP enabled.",
            "开启 CCR.UNALIGN_TRP 时发生非对齐内存访问。",
            "Check packed struct casts or LDM/STM alignment.",
            "检查 packed 结构体强转或 LDM/STM 地址对齐。",
        ),
        (
            9,
            "DIVBYZERO",
            "Integer division by zero with CCR.DIV_0_TRP enabled.",
            "开启 CCR.DIV_0_TRP 时发生整数除零。",
            "Guard divisor before SDIV/UDIV at the stacked PC.",
            "检查压栈 PC 处除法运算的除数是否为 0。",
        ),
    ] {
        if ufsr & (1 << bit) != 0 {
            push_finding(
                &mut out,
                l,
                "CFSR.UFSR",
                name,
                en,
                zh,
                hint_en,
                hint_zh,
                true,
            );
        }
    }

    for (bit, name, en, zh) in [
        (
            0,
            "HALTED",
            "Core halted by debug request / step.",
            "核心因调试请求或单步进入停机。",
        ),
        (
            1,
            "BKPT",
            "Breakpoint (BKPT / FPB) hit.",
            "命中软件或硬件断点（BKPT / FPB）。",
        ),
        (
            2,
            "DWTTRAP",
            "DWT watchpoint triggered.",
            "触发 DWT 数据观察点。",
        ),
        (
            3,
            "VCATCH",
            "Vector catch triggered.",
            "触发异常向量捕获（Vector Catch）。",
        ),
        (
            4,
            "EXTERNAL",
            "External EDBGRQ debug request.",
            "外部 EDBGRQ 调试请求。",
        ),
    ] {
        if regs.dfsr & (1 << bit) != 0 {
            push_finding(&mut out, l, "DFSR", name, en, zh, "", "", false);
        }
    }

    if regs.afsr != 0 {
        out.push(FaultFinding {
            register: "AFSR",
            code: format!("{:#010X}", regs.afsr),
            summary: l
                .t(
                    "Implementation-defined auxiliary fault bits are set.",
                    "芯片厂商自定义辅助故障寄存器 AFSR 有置位。",
                )
                .to_owned(),
            hint: l
                .t(
                    "Consult the silicon vendor reference manual for AFSR bit definitions.",
                    "请查阅芯片厂商参考手册核对 AFSR 各位含义。",
                )
                .to_owned(),
            critical: true,
        });
    }

    out
}

pub(crate) fn decode_riscv(regs: RiscvFaults, l: Language) -> Vec<FaultFinding> {
    let mut out = Vec::new();
    let is_rv64 = regs.xlen == 64;
    let intr_bit = if is_rv64 { 1u64 << 63 } else { 1u64 << 31 };
    let is_interrupt = regs.mcause & intr_bit != 0;
    let code = regs.mcause & !intr_bit;
    let fmt_addr = |value: u64| {
        if is_rv64 {
            format!("{value:#018X}")
        } else {
            format!("{:#010X}", value as u32)
        }
    };

    if is_interrupt {
        let (name, en, zh) = match code {
            1 => (
                "S-Software",
                "Supervisor software interrupt.",
                "监管态软件中断。",
            ),
            3 => (
                "M-Software",
                "Machine software interrupt.",
                "机器态软件中断。",
            ),
            5 => (
                "S-Timer",
                "Supervisor timer interrupt.",
                "监管态定时器中断。",
            ),
            7 => ("M-Timer", "Machine timer interrupt.", "机器态定时器中断。"),
            9 => (
                "S-External",
                "Supervisor external interrupt.",
                "监管态外部中断。",
            ),
            11 => (
                "M-External",
                "Machine external interrupt.",
                "机器态外部中断。",
            ),
            _ => (
                "Platform-IRQ",
                "Platform / custom interrupt.",
                "平台或芯片自定义中断。",
            ),
        };
        out.push(FaultFinding {
            register: "mcause",
            code: format!("IRQ {code} ({name})"),
            summary: l.t(en, zh).to_owned(),
            hint: format!(
                "{} {}",
                l.t("Interrupted PC (mepc):", "被打断的 PC（mepc）："),
                fmt_addr(regs.mepc)
            ),
            critical: false,
        });
    } else if regs.mcause != 0 || regs.mepc != 0 || regs.mtval != 0 {
        let (name, en, zh, hint_en, hint_zh) = match code {
            0 => (
                "INST_MISALIGNED",
                "Instruction address misaligned.",
                "取指地址非对齐。",
                "Inspect mepc and mtval for an unaligned branch target.",
                "检查 mepc 与 mtval 对应的非对齐跳转地址。",
            ),
            1 => (
                "INST_ACCESS_FAULT",
                "Instruction access fault (PMP / bus / unmapped fetch).",
                "取指访问错误（PMP 拦截、总线错或未映射区）。",
                "Check PMP permissions and Flash/XPI mapping at mepc / mtval.",
                "排查 mepc / mtval 地址处的 PMP 权限与 Flash/XPI 映射。",
            ),
            2 => (
                "ILLEGAL_INST",
                "Illegal instruction exception.",
                "非法指令异常。",
                "Check opcode in mtval and instruction at mepc (e.g. disabled FPU/VPU or corrupted code).",
                "查看 mtval 中的指令编码与 mepc 地址（常见为 FPU 未使能或代码区损坏）。",
            ),
            3 => (
                "BREAKPOINT",
                "EBREAK or hardware trigger breakpoint exception.",
                "EBREAK 指令或硬件触发器断点异常。",
                "Check mepc for an EBREAK instruction or active debug trigger.",
                "检查 mepc 处的 EBREAK 指令或已安装的调试触发器。",
            ),
            4 => (
                "LOAD_MISALIGNED",
                "Load address misaligned.",
                "加载（Load）地址非对齐。",
                "Inspect faulting address in mtval and instruction at mepc.",
                "查看 mtval 中的非对齐加载地址与 mepc 处指令。",
            ),
            5 => (
                "LOAD_ACCESS_FAULT",
                "Load access fault (PMP / invalid peripheral or RAM read).",
                "加载（Load）访问错误（PMP 或非法外设/内存读）。",
                "Inspect mtval for the faulting read address and check bus/PMP/clock.",
                "查看 mtval 定位出错读地址，核对总线映射、PMP 与外设时钟。",
            ),
            6 => (
                "STORE_MISALIGNED",
                "Store/AMO address misaligned.",
                "存储/原子操作（Store/AMO）地址非对齐。",
                "Inspect faulting address in mtval and instruction at mepc.",
                "查看 mtval 中的非对齐写地址与 mepc 处指令。",
            ),
            7 => (
                "STORE_ACCESS_FAULT",
                "Store/AMO access fault (PMP / read-only or invalid write).",
                "存储/原子操作（Store/AMO）访问错误（写只读区、PMP 或无效地址）。",
                "Inspect mtval for the faulting write address.",
                "查看 mtval 定位出错写地址，排查只读区或未使能外设。",
            ),
            8 => (
                "ECALL_U",
                "Environment call from User mode.",
                "用户态（U-mode）环境调用 ECALL。",
                "System call trap from mepc.",
                "由 mepc 发起的系统调用陷入。",
            ),
            9 => (
                "ECALL_S",
                "Environment call from Supervisor mode.",
                "监管态（S-mode）环境调用 ECALL。",
                "Supervisor/SBI call trap from mepc.",
                "由 mepc 发起的 SBI/监管态调用陷入。",
            ),
            11 => (
                "ECALL_M",
                "Environment call from Machine mode.",
                "机器态（M-mode）环境调用 ECALL。",
                "Check RTOS yield/trap handler at mepc.",
                "检查 mepc 处的 RTOS 调度或陷入处理。",
            ),
            12 => (
                "INST_PAGE_FAULT",
                "Instruction page fault.",
                "取指缺页异常。",
                "Inspect virtual address in mtval and page tables.",
                "检查 mtval 中的虚拟地址及页表映射。",
            ),
            13 => (
                "LOAD_PAGE_FAULT",
                "Load page fault.",
                "加载缺页异常。",
                "Inspect virtual address in mtval and read permissions.",
                "检查 mtval 中的虚拟地址及页表读权限。",
            ),
            15 => (
                "STORE_PAGE_FAULT",
                "Store/AMO page fault.",
                "存储/原子操作缺页异常。",
                "Inspect virtual address in mtval and write permissions.",
                "检查 mtval 中的虚拟地址及页表写权限。",
            ),
            _ => (
                "CUSTOM_EXC",
                "Custom or reserved RISC-V synchronous exception.",
                "自定义或保留的 RISC-V 同步异常。",
                "Consult the SoC manual for this mcause code along with mepc and mtval.",
                "请结合 mepc 与 mtval 查阅芯片手册中该 mcause 编码说明。",
            ),
        };
        out.push(FaultFinding {
            register: "mcause",
            code: format!("EXC {code} ({name})"),
            summary: l.t(en, zh).to_owned(),
            hint: format!(
                "{} · mepc={} · mtval={}",
                l.t(hint_en, hint_zh),
                fmt_addr(regs.mepc),
                fmt_addr(regs.mtval)
            ),
            critical: !matches!(code, 3 | 8 | 9 | 11),
        });
    }

    let dcsr_cause = (regs.dcsr >> 6) & 0x7;
    if dcsr_cause != 0 {
        let (name, en, zh) = match dcsr_cause {
            1 => (
                "ebreak",
                "Entered Debug Mode via EBREAK.",
                "通过 EBREAK 进入调试模式。",
            ),
            2 => (
                "trigger",
                "Entered Debug Mode via hardware trigger.",
                "通过硬件触发器进入调试模式。",
            ),
            3 => (
                "haltreq",
                "Entered Debug Mode via external halt request.",
                "通过外部暂停请求（haltreq）进入调试模式。",
            ),
            4 => (
                "step",
                "Entered Debug Mode after single-step.",
                "单步执行完成后进入调试模式。",
            ),
            5 => (
                "resethaltreq",
                "Halted immediately out of reset (resethaltreq).",
                "复位后立即停机（resethaltreq）。",
            ),
            _ => ("other", "Debug Mode entry cause.", "调试模式进入原因。"),
        };
        out.push(FaultFinding {
            register: "dcsr.cause",
            code: format!("{dcsr_cause} ({name})"),
            summary: l.t(en, zh).to_owned(),
            hint: String::new(),
            critical: false,
        });
    }

    if regs.mstatus != 0 {
        let mpp = match (regs.mstatus >> 11) & 0x3 {
            0 => "U-mode",
            1 => "S-mode",
            3 => "M-mode",
            _ => "Reserved",
        };
        let mie = (regs.mstatus >> 3) & 1;
        let mpie = (regs.mstatus >> 7) & 1;
        out.push(FaultFinding {
            register: "mstatus",
            code: format!("MPP={mpp} · MIE={mie} · MPIE={mpie}"),
            summary: l
                .t(
                    "Privilege mode prior to trap and global interrupt enable flags.",
                    "陷入前的特权级及全局中断使能状态。",
                )
                .to_owned(),
            hint: String::new(),
            critical: false,
        });
    }

    out
}

pub(crate) fn format_report(arch: FaultArch, findings: &[FaultFinding], l: Language) -> String {
    let header = match arch {
        FaultArch::CortexM => l.t("Cortex-M Fault Summary", "Cortex-M 故障诊断摘要"),
        FaultArch::Riscv => l.t("RISC-V Trap / Fault Summary", "RISC-V 异常诊断摘要"),
    };
    let mut lines = vec![header.to_owned()];
    if findings.is_empty() {
        lines.push(
            l.t("No active fault bits detected.", "未检测到置位的故障标志。")
                .to_owned(),
        );
    } else {
        for item in findings {
            let mut line = format!("[{}] {}: {}", item.register, item.code, item.summary);
            if !item.hint.is_empty() {
                line.push_str(" — ");
                line.push_str(&item.hint);
            }
            lines.push(line);
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_cortex_m_escalated_precise_bus_fault_with_bfar() {
        let regs = CortexMFaults {
            cfsr: (1 << 15) | (1 << 9),
            hfsr: 1 << 30,
            dfsr: 1,
            mmfar: 0,
            bfar: 0xDEAD_BEE0,
            afsr: 0,
        };
        let findings = decode_cortex_m(regs, Language::English);
        assert!(findings
            .iter()
            .any(|f| f.register == "HFSR" && f.code == "FORCED"));
        assert!(findings
            .iter()
            .any(|f| f.register == "CFSR.BFSR" && f.code == "PRECISERR"));
        assert!(findings
            .iter()
            .any(|f| f.register == "BFAR" && f.code == "0xDEADBEE0"));
        assert!(findings
            .iter()
            .any(|f| f.register == "DFSR" && f.code == "HALTED"));
    }

    #[test]
    fn decodes_cortex_m_armv8m_stack_overflow_and_divbyzero() {
        let regs = CortexMFaults {
            cfsr: (1 << 25) | (1 << 20) | (1 << 7) | (1 << 1),
            mmfar: 0x2000_0010,
            ..Default::default()
        };
        let findings = decode_cortex_m(regs, Language::Chinese);
        assert!(findings.iter().any(|f| f.code == "STKOF"));
        assert!(findings.iter().any(|f| f.code == "DIVBYZERO"));
        assert!(findings.iter().any(|f| f.code == "DACCVIOL"));
        assert!(findings
            .iter()
            .any(|f| f.register == "MMFAR" && f.code == "0x20000010"));
    }

    #[test]
    fn decodes_riscv_rv32_load_access_fault_and_dcsr_cause() {
        let regs = RiscvFaults {
            xlen: 32,
            mcause: 5,
            mepc: 0x8000_1234,
            mtval: 0x4000_0000,
            mstatus: (3 << 11) | (1 << 7),
            dcsr: 3 << 6,
        };
        let findings = decode_riscv(regs, Language::English);
        assert!(findings
            .iter()
            .any(|f| f.register == "mcause" && f.code.contains("LOAD_ACCESS_FAULT") && f.critical));
        assert!(findings
            .iter()
            .any(|f| f.register == "dcsr.cause" && f.code.contains("haltreq")));
        assert!(findings
            .iter()
            .any(|f| f.register == "mstatus" && f.code.contains("M-mode")));
    }

    #[test]
    fn decodes_riscv_rv64_timer_interrupt_without_marking_critical() {
        let regs = RiscvFaults {
            xlen: 64,
            mcause: (1u64 << 63) | 7,
            mepc: 0xFFFF_FFFF_8000_0100,
            ..Default::default()
        };
        let findings = decode_riscv(regs, Language::English);
        assert!(findings
            .iter()
            .any(|f| f.code.contains("IRQ 7 (M-Timer)") && !f.critical));
    }
}
