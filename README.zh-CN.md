# ProbeX 上位机工具工作区

[English](README.md) | [简体中文](README.zh-CN.md)

[![Host tools](https://github.com/probex-embedded/probex-host-tools/actions/workflows/host-tools.yml/badge.svg)](https://github.com/probex-embedded/probex-host-tools/actions/workflows/host-tools.yml)

从 [Releases](https://github.com/probex-embedded/probex-host-tools/releases) 下载 Windows x86_64（ZIP）、Linux x86_64 或 macOS arm64 / x86_64（tar.gz）便携包。解压后保留目录结构。各包包含 Desktop、SPI 和 FPGA 编程器、CLI、GDB Server、MCP 及 FPGA 后端。Linux 和 macOS 另含 Unix 套接字守护进程 `probexd`。这些包未做发行签名或公证。

PR 在四种环境运行测试。`main` 推送和手动运行还会构建、解压验证并上传 Actions 产物。维护者推送以 `v` 加数字开头的版本标签（如 `v1.2.3`）后，四项任务全部通过才会发布 GitHub Release 和 `SHA256SUMS`。含连字符的标签发布为预发布版。

`main` 分支的打包版本取最近可达的 `v` 加数字开头的 Git 标签，去掉开头的 `v`，再加上 12 位短提交号，例如 `0.2.1+661a8aab384f`。本地打包需要完整的 Git 历史和标签。标签发布只使用标签版本，例如 `v1.2.3-rc.1` 对应 `1.2.3-rc.1`。

包根目录 `BUILD-INFO.json` 的 `version`、Desktop 和两个独立编程器的“关于”页、各 ProbeX 程序的 `--version` 使用同一版本。打包后会逐个检查，版本不一致时停止发布。其他分支打包沿用 Desktop 版本，直接用 Cargo 构建时各程序使用自身的 crate 版本。第三方 openFPGALoader 保留上游版本。

**快速开始**　在仓库根目录运行以下命令，查看 CLI 帮助，无需连接探针。

```sh
cargo build --locked -p probex-cli
./target/debug/probex-cli --help
```

> **首次使用请先阅读：[ProbeX 上位机工具完整使用指南](docs/USER-GUIDE.zh-CN.md)（[English](docs/USER-GUIDE.md)）**——包含 30 秒工具选型、编译与 Linux USB 权限配置、首次自检、烧录 / GDB / RTT / CLI / AI MCP 实战流程与故障排查。

本目录是 ProbeX USB V2.0 直连上位机工作区，涵盖跨平台桌面客户端、命令行工具、GDB 调试服务、AI MCP 服务端、共享运行时守护进程 `probexd`、HPMicro XPI NOR Flashloader，以及面向 OpenOCD、`probe-rs` 与 `openFPGALoader` 的上游补丁。

**ProbeX Lite** 是 USB 产品系列名。查看 `probe-info` 的 `firmware.profile_id` 可识别板型，3 表示 HSLink Pro v1.2.1，6 表示 akaLink Lite。各项操作以当前固件枚举的隧道和实例能力为准。

akaLink Lite 的 SN74LVC1T45 将探针侧 3.3 V 信号转换为目标侧电平。目标侧由 J103.1 的 VTref 供电，调试范围为 1.7–5.0 V。固件上报只读 Auto（`preset_mask=0x0020`，`supports_preset_config=false`），目标侧 `io_mv` 跟随有效的 `vref_mv`。仍上报固定档的旧固件需升级后才能显示自动跟随。

---

[Linux 共享调试指南](docs/Linux-Daemon.zh-CN.md)涵盖Unix 套接字共享、探针选择、MCP 客户端配置、CLI 脚本和多核 GDBServer。

**CH32X315 与 CH32V407VET6 调试** — 两者都可选择 `wch-sdi` 或 `wch-rvswd`。若 RVSWD 首次连接返回 I/O 故障，上位机会通过 SDI 核对接口和芯片 ID，再切换至 RVSWD。探针支持 8 MHz 时，切换前后都用此参考频率连接 SDI。仅当会话切换过接口时，正常释放才会恢复 SDI。`core-info` 按芯片和内核标识报告触发器能力。已测 V407 支持执行断点和数据观察点，已测 X315 仅启用执行断点。两块板均通过停机 RTT 回显测试。详见 [CLI 说明](cli/README.zh-CN.md)。

PLUS RV72 的 SDI 频率是脉冲参考值，Auto 优先 8 MHz。RVSWD 频率是数据段时钟，Auto 从探针声明的最高档开始，上限 30 MHz。只有 Auto 在建链遇到 I/O 故障或超时时才尝试其他档位。固定 SDI 在这种情况下仅按原频率重试一次引脚配置。CH32X315 在 5 MHz 偶发识别失败，建议优先使用 8 MHz。若上次会话中断在双线模式，SDI Auto 可核对 CPBR 和双模芯片 ID 后恢复单线。连接失败后先检查电源、共地、SWIO 和双线所需的 SWCLK。

四个前端将非零 WCH 固定值按精确档位校验。直接使用 runtime 时，默认仍按请求上限向下选档，设置 `SessionConfig.exact_wch_clock` 可启用精确匹配。正常发现后查看 `clock_hz` 和 `wch`，分别获取探针返回的实际档位和靶片、请求值、推荐值、切换参考频率。

连接 PLUS RV72 和 CH32X315 的 SWIO、SWCLK 并共地。在 `./` 中将 `PROBEX_PLUS_HANDLE` 导出为探针的 `BUS:ADDR`，依次运行以下真机检查。测试会切换调试接口，不擦写 Flash。

```sh
cargo test -p probex-runtime --test plus_wch -- --ignored --nocapture
(cd desktop && cargo test --locked desktop_plus_wch_hil -- --ignored --nocapture)
```

[WCH 内核分类](docs/WCH-cores.zh-CN.md)按厂商图表列出 53 个系列。目录中的内核标签不改变探测到的调试能力。

**原生调试**。Cortex-M 和 RV32 共用核心状态、停机快照、运行控制、硬件点位及回执查询的操作名。调用扩展前先检查协商能力。旧版 JSON 名称仍可读取。使用条件单步和点位查询时，请匹配客户端与守护进程版本。

## 工具一览与文档入口

| 工具 | 形态 | 适用场景 | 详细手册 |
|---|---|---|---|
| **`probex-desktop`** | 桌面 GUI（`desktop/`，Rust `1.98.1`） | 探针自检与引脚图、MCU 烧录、项目文件与固件监视、GDB 服务器、RTT/UART 控制台、Arm 与 RISC-V 实时采样、在线检视与 AI 审批 | [简体中文](desktop/README.zh-CN.md) · [English](desktop/README.md) |
| **`probex-spi-programmer`** | 独立 SPI GUI（`desktop/`） | 通过 SPI 隧道 `0x11` 直接识别外部 SPI NOR Flash、读取 SFDP、`.bin` 烧录校验及 QE/区块保护控制 | [简体中文](desktop/README.zh-CN.md#5-独立-spi-nor-烧录器probex-spi-programmer) · [English](desktop/README.md#5-standalone-spi-nor-programmer-probex-spi-programmer) |
| **`probex-fpga-programmer`** | 独立 FPGA GUI（`desktop/`） | 通过 Raw JTAG / `openFPGALoader` 与 SPI 隧道烧录多厂商 FPGA 开发板并运行 Vivado XVC 服务 | [简体中文](desktop/README.zh-CN.md#6-独立-fpga-烧录与-vivado-xvcprobex-fpga-programmer) · [English](desktop/README.md#6-standalone-fpga-programmer--vivado-xvc-probex-fpga-programmer) |
| **`probex-cli`** | 命令行工具（`cli/`） | 终端交互手调、内存/寄存器读写、Flash 烧录、RAM 测速、周期采集、RTT、独立 GPIO 控制与 CI/HIL JSON 自动化 | [简体中文](cli/README.zh-CN.md) · [English](cli/README.md) |
| **`probex-gdbserver`** | GDB RSP 服务端 | 接入 `riscv64-unknown-elf-gdb`、`arm-none-eabi-gdb`、VS Code 或 CLion 进行断点调试与 `load` 烧录 | [简体中文](crates/probex-gdbserver/README.zh-CN.md) · [English](crates/probex-gdbserver/README.md)（[脚本语法](crates/probex-script/board/scripts/README.zh-CN.md)） |
| **`probex-mcp`** | AI MCP 服务端 | 让 Claude Code、Cursor、Antigravity、Codex 等 AI 助手安全调试真机、读外设、烧录与采集实时波形 | [简体中文](crates/probex-mcp/README.zh-CN.md) · [English](crates/probex-mcp/README.md) |
| **`probexd`** | 本地共享守护进程（`probex-runtime`） | 通过租约协调多客户端探针访问，Desktop 提供人工审批 | 见 [完整使用指南](docs/USER-GUIDE.zh-CN.md#场景-e接入-ai-编程助手与人机协同调试probex-mcp--desktop--probexd) |

在 RISC-V 会话中，`probex_core_control` 可通过 `context="brief"` 或 `context="fault"` 在同一次调用中取回停机寄存器。用 `probex_symbols_load` 绑定 ELF 后，设置 `context="breakpoint"` 还可同时获取停机原因、源码行、调用栈、函数参数、局部变量和指定的全局变量。用 `callers` 选择调用者栈帧，用 `name.**` 展开嵌套结构体和数组。显式解引用仅在指定的 `pointer_ranges` 内执行。

RV32 断点上下文要求探针支持 `STOP_SNAPSHOT` 和 `DM_READV`。JTAG、cJTAG、WCH SDI 和 RVSWD 共用 DM 命令。用 `core-info --json` 查看 `probe_native_operations`。旧版 WCH 固件仍可用基础调试命令。主机用 DWARF 限定栈帧预读，探针通过 `DM_WALK` 在指定 RAM 范围和字节预算内完成最多三跳指针追踪。多 hart 会话也可对当前已选中且已确认是 RV32 的 hart 使用 `WAIT_STOP_SNAPSHOT`（`0x3E`，能力位 63）在确认停机的同一次 USB 往返中取得寄存器和获准预读的栈帧。重复请求可在寄存器和栈帧匹配时合并有界指针追踪。每次都重新读取目标数据。

RV32 多核调试时，客户端可在切核后通过 [GDBServer 的 `qProbeXContext` 扩展](crates/probex-gdbserver/README.zh-CN.md) 一次读取选中核的六个寄存器。

---

## 快速编译、检查与测试

`./`（Rust `1.87.0`）与 `desktop/`（Rust `1.98.1`）是两个独立的 Cargo 工作区，请在对应目录内执行 `cargo`：

```bash
# 在 ./ 目录下执行
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 编译核心可执行文件（产物位于 target/release/）
cargo build --release -p probex-cli -p probex-gdbserver -p probex-mcp

# 如需开启 Arm Cortex-M 烧录目录、MCP HTTP 或 probexd 守护进程：
cargo build --release -p probex-cli --features cortex-m
cargo build --release -p probex-gdbserver --features cortex-m
cargo build --release -p probex-mcp --features "cortex-m-bundled,http"
cargo build --release -p probex-runtime --bin probexd --features cortex-flash
```

```bash
# 在 desktop/ 目录下执行
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked --bins
```

> 硬件相关测试均已标记 `#[ignore]`，无需连接实物探针即可安全运行 `cargo test`。Linux USB udev 规则与完整构建说明见 [使用指南 · 环境准备](docs/USER-GUIDE.zh-CN.md#2-环境准备与编译安装)。

### JTAG 与 cJTAG 的 RISC-V 调试原语

为兼容旧探针，四线 JTAG 首次识别时，如果 GET_INTERFACE_INFO 返回 `IO_FAULT` 或 `VERSION_MISMATCH` 且原始 JTAG 隧道可用，上位机会同步 TAP 并重试一次。再次失败时直接上报错误。

目标须支持 30 MHz cJTAG 和 100 kHz、30 MHz 四线 JTAG。在 `.` 目录下独占探针，执行以下命令，可绕过上位机恢复逻辑，检查每次切换后首次读取的 IDCODE。

```sh
PROBEX_HIL_PROBE='YOUR_PROBE_SERIAL' cargo test --locked -p probex-core --lib cjtag_to_jtag_first_read_hil -- --ignored
```

正式 CLI、交互式 shell 和脚本均支持 [`primitive-read`](cli/README.zh-CN.md#primitive-read)，通过 `--daemon off` 使用直连 USB。

RISC-V 四线 JTAG 首次发现目标返回 `IoFault` 时，若探针提供原始 JTAG 隧道，主机会发送 24 个时钟重新同步 TAP，再查询一次。此操作不复位 CPU。

独立读取 DMCONTROL、DMSTATUS、Hart 状态、GPR、DPC 和 DCSR 时，可使用 `UsbTransport::exchange_primitive_reads`。每次 OUT 最多合并 16 条请求，总长不超过 504 字节，每条独立标记并按序校验。读寄存器前请先暂停靶核。读取 Hart 状态可能确认待处理的复位事件。窗口中一条请求失败时，其余已提交的请求仍可能执行。相互依赖的操作和写入继续使用单请求接口。

在 HPM5100 台架上，从 `./` 运行 `cargo run --release -p probex-core --example primitive_latency -- BUS:ADDR`，将 `BUS:ADDR` 换成探针编号。默认使用 50 MHz JTAG。在探针编号后加 `cjtag 30000000` 可选择 30 MHz OScan1。示例临时暂停运行中的靶核，逐条核对回执并恢复原运行状态，分别报告整组延迟和每秒请求数。

将已准备好的独立 OScan1 扫描交给 `Session::cjtag_execute_packed_window` 即可。主机会先校验整组输入，每条支持 1–256 拍。空列表不发包，直连 USB 单条直接发送，两条或三条合成一次 OUT，四条及以上最多保持四条在途，每收到两条回执就补两条。主机不会等待后续调用凑包。每条回执按顺序核对标签，固件拒绝请求时停止补发并排空回执，此时最多还有三条后续扫描可能执行。遇到依赖关系时先结束本组，检查回读后再提交下一条。固定两条独立扫描仍可使用 `Session::cjtag_execute_packed_pair`。

直连 USB 通过 HELLO 的第 0 位协商 OScan1 回执合包。协商成功时，两条独立回执可共用一次 IN，主机仍逐条检查标签、状态及拍数。旧探针及未请求合包的主机继续使用单条回执。

Linux 的共享 USB 传输层在打开探针时预提交 4 个批量 IN 请求。独立的 `nusb-events` 线程交付完成的缓冲区并从有限的缓冲池补交 IN，周期采集仍使用 64 个请求。调用线程检查标签和 OUT 完成状态。这样可以在调用线程暂停时继续接收数据，但无法保证主机响应时限。

在专用 HPM5100EVK 台架上，运行 `cargo run --release -p probex-core --example sba_word_latency -- BUS:ADDR BUILD_UTC NEW_OUTPUT_DIR 8192 --allow-scratch` 可测量 25 MHz JTAG 下单次 `Session::write_memory_via` 的 SBA 写入耗时。示例临时暂停 hart 0 并改写 `0x011B0000` 的一个字，每次写入后在计时区间外读回核验。结束时恢复原字、核对寄存器并恢复初始运行状态。预热 64 次后按采集顺序将纳秒记录写入 `ns.json`。

在 HPM5100 台架上运行 `cargo run --release -p probex-core --example oscan_pairs -- BUS:ADDR BUILD_UTC --trend --auto`，传入探针编号和固件 UTC 构建时间。测试覆盖上报的所有 OScan1 频率，按每组 1、2、3、4、5、9、12 条对比串行和自动调度。JSON 每个时间值表示整组耗时，单位为纳秒。测试会临时暂停 hart 0，核对寄存器并恢复原运行状态。单用 `--trend` 可对比串行与双请求，`--trend --window` 可按每组 12 条对比串行、双请求和滑动窗口。

---

## Rust 工作区模块

工作区定义于 [`Cargo.toml`](Cargo.toml)（`edition = "2021"`、`rust-version = "1.87"`、`BSD-3-Clause`），桌面客户端位于独立的 [`desktop/Cargo.toml`](desktop/Cargo.toml)：

| Crate | 类型 | 职责说明 | 文档 |
|---|---|---|---|
| `probex-cli` | 可执行程序 | 探针诊断、交互式/自动化调试、内存读写、Flash 烧录、RTT 与 GPIO | [简体中文](cli/README.zh-CN.md) · [English](cli/README.md) |
| `probex-gdbserver` | 可执行程序 + 库 | 直连 USB GDB RSP 调试服务，内置 Flash 烧录引擎与 `.hpscript` 板级脚本 | [简体中文](crates/probex-gdbserver/README.zh-CN.md) · [English](crates/probex-gdbserver/README.md) |
| `probex-mcp` | 可执行程序 + 库 | 面向 AI 的 MCP 服务端（stdio / Streamable HTTP），提供 29 个安全标注工具 | [简体中文](crates/probex-mcp/README.zh-CN.md) · [English](crates/probex-mcp/README.md) |
| `probex-runtime` | 库 + `probexd` | 统一会话引擎、客户端运行时与本地多工具共享守护进程 `probexd` | — |
| `probex-core` | 库 | 基于 `nusb` 的 USB V2.0 驱动、协议编解码以及 ARM / RISC-V / WCH / Raw / cJTAG / RTT 核心引擎 | [INTERFACE.md](crates/probex-core/INTERFACE.md) |
| `probex-proto` | 库 | 上位机共享协议、会话、目标状态、电气控制与结构化错误类型 | — |
| `probex-cortex` | 库 | 可移植 Cortex-M 镜像解析、CMSIS DFP / FLM 与 Flash 烧录引擎 | — |
| `probex-devices` | 库 | 独立 SPI NOR 与 FPGA 烧录引擎及离线器件目录 | — |
| `probex-symbols` | 库 | ELF/DWARF 符号、SEGGER RTT 符号定位与 CMSIS-SVD 外设解析服务 | — |
| `probex-script` | 库 | 器件无关的 `.hpscript` 目标初始化脚本解析器与虚拟机 | [脚本语法](crates/probex-script/board/scripts/README.zh-CN.md) |
| `probex-device-picker` | 库 | CLI 与 GDB Server 共用的图形化目标搜索选择窗口 | — |
| `probex-targets` | 库 | CLI / GDB / Desktop 共用的 RISC-V 目标板卡目录与连接配置 | [目录](crates/probex-targets/boards.json) |
| `rsp` | 库 | GDB Remote Serial Protocol (RSP) 服务端/客户端编解码器 | — |
| `hpm-rtt` | 库 | HPMicro 目标芯片软件 SEGGER RTT 辅助传输库 | — |
| `rv32-breakpoint-step` | 库 | RV32 断点替换与单步指令规划库 | [说明文档](crates/rv32-breakpoint-step/README.md) |

前端通过注入的 `RuntimeClient` 访问直连 USB 或本地守护进程。内存与寄存器访问使用 `open_target`，Cortex 脚本使用 `open_cortex_wire`，依赖 Flashloader 的 RISC-V 烧录和擦除使用 `open_riscv_flash`，队列传输使用 `open_spi_port` 或 `open_jtag_port`。目标会话和 RISC-V 烧录会话正常结束时调用 `finish()` 可获知清理错误，提前返回时也会自动清理。GDB 使用 `open_riscv_target` 在多 Hart 初始化和延迟探测期间持有控制租约。

Desktop 对单个任务采用协作式取消。SPI 和 JTAG 队列停止提交新包，并收完已提交包的回执。急停还会向共享的 Daemon 连接发送取消请求。Daemon 模式下，普通断开只释放当前客户端的租约，最后一个租约释放时才关闭引擎。若恢复目标状态失败且引擎仍可用，可用原会话 ID 重试 `detach(session, false)`。若引擎已退出，则需重新连接。

---

## Flashloader 与上游补丁

- **HPM XPI NOR Flashloader（[`flashloader/`](flashloader/)）**：
  - 架构与接口说明：[简体中文](flashloader/README.zh-CN.md) · [English](flashloader/README.md)
  - 统一 Loader 函数表与编译构建：[简体中文](flashloader/unified/README.zh-CN.md) · [English](flashloader/unified/README.md)
  - 芯片 Profile 指南：[HPM5151](flashloader/targets/hpm5151/README.md) · [HPM6880](flashloader/targets/hpm6880/README.md) · [HPM6P81](flashloader/targets/hpm6p81/README.md)
- **上游调试器补丁（[`patches/`](patches/)）**：
  - [`patches/openocd/`](patches/openocd)：ProbeX USB V2.0 OpenOCD 补丁 `0001`–`0021`
  - [`patches/probe-rs/`](patches/probe-rs)：ProbeX USB V2.0 `probe-rs` 补丁 `0001`–`0015`
  - [`patches/openfpgaloader/`](patches/openfpgaloader)：[openFPGALoader Raw JTAG 支持指南](patches/openfpgaloader/README.md)

## 许可证

ProbeX 原创代码采用 [BSD-3-Clause](LICENSE)。第三方代码、补丁及编程算法保留各自的许可条款。详见 [第三方说明](THIRD_PARTY.md)。
