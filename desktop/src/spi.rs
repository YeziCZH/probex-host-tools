// SPDX-License-Identifier: BSD-3-Clause
//! Desktop compatibility constructors for the shared `probex-devices` SPI engine.

use probex_runtime::RuntimeClient;

pub use probex_devices::spi::*;

pub fn open_flash(
    runtime: &RuntimeClient,
    id: &str,
    hz: u32,
    chip: Option<&FlashChip>,
) -> Result<Bus, String> {
    Bus::open_flash(runtime, id, hz, chip)
}
