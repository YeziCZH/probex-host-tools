# ProbeX Host Tools

[English](README.md) | [简体中文](README.zh-CN.md)

[![Host tools](https://github.com/probex-embedded/probex-host-tools/actions/workflows/host-tools.yml/badge.svg)](https://github.com/probex-embedded/probex-host-tools/actions/workflows/host-tools.yml)

Download portable builds from [Releases](https://github.com/probex-embedded/probex-host-tools/releases) for Windows x86_64 (ZIP), Linux x86_64 or macOS arm64 / x86_64 (tar.gz). Keep the extracted directory intact. Each bundle includes Desktop, the SPI and FPGA programmers, CLI, GDB server, MCP and the FPGA backend. Linux and macOS also include the Unix socket daemon `probexd`. These builds have no distribution signature or notarization.

Pull requests run tests on all four runners. Pushes to `main` and manual runs also build, extract, verify and upload Actions artifacts. Pushing a version tag beginning with `v` and a digit (such as `v1.2.3`) publishes a GitHub Release with `SHA256SUMS` only after all four jobs pass. Tags containing a hyphen produce prereleases.

Bundles built on `main` use the nearest reachable Git tag starting with `v` and a digit, without the leading `v`, plus the 12-character commit ID (e.g. `0.2.1+661a8aab384f`). Use a full checkout with tags for local packaging. Tagged releases use only the tag version (e.g. `v1.2.3-rc.1` → `1.2.3-rc.1`).

The top-level `BUILD-INFO.json` version, the About screens in Desktop and both programmers, and each ProbeX executable’s `--version` share this value. Packaging verifies each executable and blocks publication on a mismatch. Other branch bundles use the Desktop version. Direct Cargo builds use each crate’s own version. The third-party openFPGALoader helper keeps its upstream version.

**Quick start**  Run these commands from the repository root to inspect the CLI without a probe.

```sh
cargo build --locked -p probex-cli
./target/debug/probex-cli --help
```

> **New here? Start with the [ProbeX Host Tools User Guide](docs/USER-GUIDE.md) ([简体中文](docs/USER-GUIDE.zh-CN.md))** — covers choosing the right tool in 30 seconds, building and Linux USB permissions, first-time probe checks, end-to-end workflows (flashing, GDB, RTT, CLI scripting, AI MCP co-pilot), and troubleshooting.

Direct-USB host workspace for ProbeX V2.0 probes, containing the native desktop GUI, CLI, GDB server, AI MCP server, shared runtime daemon `probexd`, HPMicro XPI NOR flashloaders, and upstream patches for OpenOCD, `probe-rs`, and `openFPGALoader`.

**ProbeX Lite** is a USB product family. Check `firmware.profile_id` in `probe-info` for the board (3 for HSLink Pro v1.2.1, 6 for akaLink Lite). Use the connected firmware’s tunnel list and per-instance capabilities to decide which operations are available.

On akaLink Lite, SN74LVC1T45 level shifters translate between the 3.3 V probe side and the target side supplied by VTref on J103.1 (1.7–5.0 V for debugging). The firmware advertises read-only Auto (`preset_mask=0x0020`, `supports_preset_config=false`). Target-side `io_mv` follows valid `vref_mv` readings. Older firmware reporting a fixed preset requires an update to advertise Auto.

---

See the [Linux daemon guide](docs/Linux-Daemon.md) for sharing a RISC-V probe across CLI, MCP and GDBServer and for taking over a session.

**CH32X315 and CH32V407VET6 debugging** — Both support `wch-sdi` and `wch-rvswd`. If the first RVSWD attach returns an I/O fault, the host checks the interface and chip ID over SDI before switching to RVSWD. When supported, the host selects 8 MHz for the SDI handoff and uses the same reference on return. Normal release restores SDI only if this session switched protocols. `core-info` reports trigger capabilities by chip and core identity. The tested V407 supports execution breakpoints and data watchpoints. Only execution breakpoints are enabled on the tested X315. Both boards passed halted RTT echo tests. See the [CLI guide](cli/README.md).

On PLUS RV72, SDI Auto prefers an 8 MHz pulse reference. RVSWD Auto starts at the highest advertised data clock up to 30 MHz. Only Auto tries other rates after an attach I/O fault or timeout. Fixed SDI retries pin setup once at the same rate. Prefer 8 MHz on CH32X315 because 5 MHz identification can be intermittent. If an interrupted session left the target in two-wire mode, SDI Auto can restore single-wire mode after checking CPBR and a known dual-mode ID. On failure check target power, common ground, SWIO and the extra SWCLK connection for RVSWD.

All four frontends require an exact nonzero WCH clock. Direct runtime callers keep floor selection under the requested ceiling by default and can opt into exact matching with `SessionConfig.exact_wch_clock`. After discovery, `clock_hz` reports the probe setting and `wch` carries identity, requested and recommended rates, and the SDI handoff reference if used.

Wire SWIO, SWCLK and ground between PLUS RV72 and CH32X315. From `./`, export `PROBEX_PLUS_HANDLE` with the probe’s `BUS:ADDR` and run these hardware tests in order. They switch interfaces and leave Flash untouched.

```sh
cargo test -p probex-runtime --test plus_wch -- --ignored --nocapture
(cd desktop && cargo test --locked desktop_plus_wch_hil -- --ignored --nocapture)
```

[WCH core families](docs/WCH-cores.md) lists 53 series from WCH’s chart. Catalog labels do not change detected debug capabilities.

**Native debugging.** Cortex-M and RV32 share operation names for status, stop snapshots, run control, hardware points and receipt lookup. Check the negotiated profile before using extensions. Old JSON names remain readable. Use matching client and daemon builds for guarded stepping and point queries.

## Tools at a Glance

| Tool | Form | Best For | Manual |
|---|---|---|---|
| **`probex-desktop`** | Desktop GUI (`desktop/`, Rust `1.98.1`) | Probe diagnostics and pinouts, MCU programming, projects, Watch & Flash, GDB Server, RTT/UART consoles, Arm and RISC-V Live View, Inspector and AI approvals | [English](desktop/README.md) · [简体中文](desktop/README.zh-CN.md) |
| **`probex-spi-programmer`** | Standalone SPI GUI (`desktop/`) | Dedicated external SPI NOR flash identification, SFDP inspection, `.bin` programming/verification, QE toggle, and block protection via SPI tunnel `0x11` | [English](desktop/README.md#5-standalone-spi-nor-programmer-probex-spi-programmer) · [简体中文](desktop/README.zh-CN.md#5-独立-spi-nor-烧录器probex-spi-programmer) |
| **`probex-fpga-programmer`** | Standalone FPGA GUI (`desktop/`) | Dedicated JTAG/SPI FPGA board programming (`openFPGALoader` + SPI tunnel) and local Vivado XVC listener | [English](desktop/README.md#6-standalone-fpga-programmer--vivado-xvc-probex-fpga-programmer) · [简体中文](desktop/README.zh-CN.md#6-独立-fpga-烧录与-vivado-xvcprobex-fpga-programmer) |
| **`probex-cli`** | CLI binary (`cli/`) | Interactive shell, memory/register access, flashing, RAM benchmarks, periodic capture, RTT, standalone GPIO control, and CI/HIL JSON automation | [English](cli/README.md) · [简体中文](cli/README.zh-CN.md) |
| **`probex-gdbserver`** | GDB RSP server | Connecting `riscv64-unknown-elf-gdb`, `arm-none-eabi-gdb`, VS Code, or CLion for breakpoint debugging and `load` flashing | [English](crates/probex-gdbserver/README.md) · [简体中文](crates/probex-gdbserver/README.zh-CN.md) ([Scripts](crates/probex-script/board/scripts/README.md)) |
| **`probex-mcp`** | AI MCP server | Connecting Claude Code, Cursor, Antigravity, or Codex to debug hardware, inspect peripherals, flash firmware, and stream live telemetry | [English](crates/probex-mcp/README.md) · [简体中文](crates/probex-mcp/README.zh-CN.md) |
| **`probexd`** | Shared local daemon (`probex-runtime`) | Coordinating probe access through leases with Desktop as the foreground human approver for risky agent actions | See [User Guide](docs/USER-GUIDE.md#workflow-e-connect-ai-coding-agents-with-human-oversight-probex-mcp--desktop--probexd) |

In a RISC-V session, request `context="brief"` or `context="fault"` on `probex_core_control` to get stopped registers in the same tool call. Bind a matching ELF with `probex_symbols_load` and select `context="breakpoint"` for a stop reason, source lines, call stack, parameters, local variables and selected globals. Request caller scopes with `callers`, expand nested values with `name.**` and enable explicit pointer reads only within `pointer_ranges`.

RV32 breakpoint context requires probe support for `STOP_SNAPSHOT` and `DM_READV`. JTAG, cJTAG, WCH SDI and RVSWD share DM commands. Check `probe_native_operations` in `core-info --json`. Older WCH firmware retains the base debug commands. DWARF rules limit stack prefetching. With `DM_WALK`, the probe follows up to three pointer hops within declared RAM ranges and a byte budget. For the currently selected hart with verified RV32 width, including in a multi-hart session, `WAIT_STOP_SNAPSHOT` (`0x3E`, bit 63) returns registers and authorized stack pairs in the USB exchange that detects the halt. Repeated requests can include a bounded pointer walk when registers and stack pairs match. Each capture reads fresh target data.

After switching RV32 harts, clients can use the [GDBServer `qProbeXContext` extension](crates/probex-gdbserver/README.md) to read six live registers in one request.

---

## Quick Build, Lint & Test

`./` (Rust `1.87.0`) and `desktop/` (Rust `1.98.1`) are separate Cargo workspaces. Always run `cargo` from inside the matching directory:

```bash
# Run inside ./
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Build core binaries (emitted to target/release/)
cargo build --release -p probex-cli -p probex-gdbserver -p probex-mcp

# Optional features: bundled Arm Cortex-M flashing, MCP HTTP transport, and probexd
cargo build --release -p probex-cli --features cortex-m
cargo build --release -p probex-gdbserver --features cortex-m
cargo build --release -p probex-mcp --features "cortex-m-bundled,http"
cargo build --release -p probex-runtime --bin probexd --features cortex-flash
```

```bash
# Run inside desktop/
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked --bins
```

> Hardware-dependent tests are marked `#[ignore]`, so `cargo test` is safe without connected probes. See the [User Guide Setup section](docs/USER-GUIDE.md#2-setup-build--usb-permissions) for Linux udev rules and feature details.

### RISC-V primitive reads over JTAG and cJTAG

For compatibility with older probes, initial four-wire JTAG discovery retries once after a TAP synchronization if GET_INTERFACE_INFO returns `IO_FAULT` or `VERSION_MISMATCH` and the raw JTAG tunnel is available. A second failure is reported to the caller.

On a dual-mode RISC-V target supporting 30 MHz cJTAG and 100 kHz / 30 MHz JTAG, run the following from `.` with exclusive access to the probe. The test checks the first IDCODE read after each handoff without host recovery.

```sh
PROBEX_HIL_PROBE='YOUR_PROBE_SERIAL' cargo test --locked -p probex-core --lib cjtag_to_jtag_first_read_hil -- --ignored
```

The CLI, shell and scripts support [`primitive-read`](cli/README.md#primitive-read) over direct USB with `--daemon off`.

On an initial RISC-V four-wire JTAG discovery `IoFault`, probes with a raw JTAG tunnel receive 24 clocks to resynchronize the TAP before one more discovery attempt. This does not reset the CPU.

Use `UsbTransport::exchange_primitive_reads` for independent DMCONTROL, DMSTATUS, hart status, GPR, DPC and DCSR reads. It packs up to 16 tagged requests into at most 504 bytes per OUT transfer and checks each response in order. Halt the hart before register reads. Hart status can acknowledge a pending reset. Requests in one window may all execute if one fails. Keep dependent operations and writes on the scalar path.

On an HPM5100 bench, run `cargo run --release -p probex-core --example primitive_latency -- BUS:ADDR` from `./` with the probe ID. The default is 50 MHz JTAG. Append `cjtag 30000000` for 30 MHz OScan1. The example temporarily halts a running hart. The example checks replies and restores the run state. It reports window latency and requests per second separately.

Pass the independent OScan1 scans currently ready to `Session::cjtag_execute_packed_window`. The host validates the entire list first (1–256 cycles per scan). An empty list does nothing. Direct USB sends one scan immediately, packs two or three into one OUT, and admits up to four at a time for longer lists, replacing two after two replies. No call waits for more work. The host checks each tag in order and drains pending replies on a firmware refusal. Up to three later scans may already execute. End the list at a dependency and check the reply before issuing the next scan. `Session::cjtag_execute_packed_pair` remains available for exactly two independent scans.

Direct USB negotiates OScan1 reply pairing with HELLO bit 0. When supported, two independent responses may share one IN transfer. Legacy probes and transports that do not request pairing continue to use separate replies. The host still verifies every tag, status and cycle count.

On Linux, the shared USB transport posts four bulk IN transfers when opening the probe. The independent `nusb-events` thread delivers completed buffers and rearms IN from a bounded pool. Periodic capture still selects a depth of 64. The caller verifies tags and checks OUT completion. This keeps the receive path active while the caller is descheduled. It cannot guarantee a host response deadline.

On the reserved HPM5100EVK fixture, `cargo run --release -p probex-core --example sba_word_latency -- BUS:ADDR BUILD_UTC NEW_OUTPUT_DIR 8192 --allow-scratch` measures individual 25 MHz JTAG writes through `Session::write_memory_via`. The example temporarily halts hart 0 and overwrites one word at `0x011B0000`. Each write is read back outside the timed interval. It restores the word, verifies registers and restores the initial run state. The output includes `ns.json` in acquisition order after 64 warmups.

On the HPM5100 fixture, run `cargo run --release -p probex-core --example oscan_pairs -- BUS:ADDR BUILD_UTC --trend --auto` with the probe ID and firmware UTC build timestamp. This compares serial and automatic scheduling over groups of 1, 2, 3, 4, 5, 9 and 12 scans at every advertised OScan1 frequency. Each JSON time covers the entire group in nanoseconds. The example temporarily halts hart 0, checks its registers and restores its run state. Use `--trend` alone to compare serial and paired submissions or `--trend --window` for the three-way comparison over 12 scans.

---

## Rust Workspace Packages

Configured in [`Cargo.toml`](Cargo.toml) (`edition = "2021"`, `rust-version = "1.87"`, `BSD-3-Clause`); the Desktop GUI lives in its standalone [`desktop/Cargo.toml`](desktop/Cargo.toml):

| Crate | Type | Description | Docs |
|---|---|---|---|
| `probex-cli` | Binary | Probe diagnostics, interactive/scripted debugging, memory access, flashing, RTT, and GPIO | [English](cli/README.md) · [简体中文](cli/README.zh-CN.md) |
| `probex-gdbserver` | Binary + Lib | Direct-USB GDB RSP server with built-in flash engines and `.hpscript` board init scripts | [English](crates/probex-gdbserver/README.md) · [简体中文](crates/probex-gdbserver/README.zh-CN.md) |
| `probex-mcp` | Binary + Lib | AI Model Context Protocol server (stdio / Streamable HTTP) with 29 safety-annotated tools | [English](crates/probex-mcp/README.md) · [简体中文](crates/probex-mcp/README.zh-CN.md) |
| `probex-runtime` | Lib + `probexd` | Shared session engine, client runtime, and multi-tool local daemon `probexd` | — |
| `probex-core` | Library | Native `nusb` USB V2.0 driver, protocol codecs, and ARM/RISC-V/WCH/Raw/cJTAG/RTT engines | [INTERFACE.md](crates/probex-core/INTERFACE.md) |
| `probex-proto` | Library | Shared host-side protocol, session, target state, electrical, and structured error types | — |
| `probex-cortex` | Library | Portable Cortex-M image, CMSIS DFP/FLM, and flash programming engine | — |
| `probex-devices` | Library | Standalone SPI NOR and FPGA programming engines and offline catalogs | — |
| `probex-symbols` | Library | ELF/DWARF symbol, SEGGER RTT discovery, and CMSIS-SVD peripheral services | — |
| `probex-script` | Library | Device-independent `.hpscript` target script parser and virtual machine | [Scripts](crates/probex-script/board/scripts/README.md) |
| `probex-device-picker` | Library | Shared searchable target selection window for CLI and GDB Server | — |
| `probex-targets` | Library | Shared RISC-V board profiles and connection information | [Catalog](crates/probex-targets/boards.json) |
| `rsp` | Library | GDB Remote Serial Protocol server/client codec | — |
| `hpm-rtt` | Library | Software SEGGER RTT transport helper for HPMicro targets | — |
| `rv32-breakpoint-step` | Library | RV32 breakpoint instruction & single-step planner | [README (中文)](crates/rv32-breakpoint-step/README.md) |

Frontends use the injected `RuntimeClient` for both direct USB and daemon connections. `open_target` covers memory and register access. Use `open_cortex_wire` for Cortex scripts, `open_riscv_flash` for loader-backed programming and erase, and `open_spi_port` or `open_jtag_port` for queued transfers. Call `finish()` on target and RISC-V flash sessions to report cleanup errors. Early returns also trigger cleanup. GDB uses `open_riscv_target` to keep its lease through multi-hart setup and deferred discovery.

Desktop cancels individual tasks cooperatively. Queued SPI and JTAG transfers stop submitting new packets and drain outstanding replies. Emergency Stop also sends cancellation requests for the shared daemon connection. In daemon mode, normal detach releases only the calling client's leases. The last lease closes the engine. If target restoration fails while the engine is still available, use the session ID to retry `detach(session, false)`. A lost engine requires a new attach.

---

## Flashloader and upstream patches

- **HPM XPI NOR Flashloader ([`flashloader/`](flashloader/))**:
  - Overview & 3-Layer Architecture: [English](flashloader/README.md) · [简体中文](flashloader/README.zh-CN.md)
  - Unified Loader Function Table & Build: [English](flashloader/unified/README.md) · [简体中文](flashloader/unified/README.zh-CN.md)
  - Target Guides: [HPM5151](flashloader/targets/hpm5151/README.md) · [HPM6880](flashloader/targets/hpm6880/README.md) · [HPM6P81](flashloader/targets/hpm6p81/README.md)
- **Upstream Debugger Patches ([`patches/`](patches/))**:
  - [`patches/openocd/`](patches/openocd): ProbeX USB V2.0 OpenOCD patches `0001`–`0021`
  - [`patches/probe-rs/`](patches/probe-rs): ProbeX USB V2.0 `probe-rs` patches `0001`–`0015`
  - [`patches/openfpgaloader/`](patches/openfpgaloader): [openFPGALoader Raw JTAG Cable Guide](patches/openfpgaloader/README.md)

## License

Original ProbeX code uses [BSD-3-Clause](LICENSE). Third-party code, patches and programming algorithms retain their respective terms. See [third-party notices](THIRD_PARTY.md).
