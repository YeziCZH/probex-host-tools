// SPDX-License-Identifier: BSD-3-Clause
use super::*;

#[test]
fn hpm_evk_views_use_their_own_connectors_and_board_nets() {
    let locations = |board: Board, mode| {
        board
            .pins(mode, Language::English, None)
            .into_iter()
            .map(|pin| (pin.pad, pin.location.label()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        locations(Board::Evk, Mode::Jtag),
        [
            ("PA06", "J2 · 9".into()),
            ("PA07", "J2 · 7".into()),
            ("PA05", "J2 · 5".into()),
            ("PA04", "J2 · 13".into()),
            ("—", "J2 · 4".into()),
        ],
    );
    assert_eq!(
        locations(Board::Evk, Mode::Uart),
        [
            ("PB15", "P1 · 7".into()),
            ("PB14", "P1 · 33".into()),
            ("—", "P1 · 9".into())
        ],
    );
    assert_eq!(
        locations(Board::Onboard, Mode::Cjtag),
        [("PB11", "D_TCK".into()), ("PA29", "D_TMS".into())],
    );
    assert_eq!(
        locations(Board::Onboard, Mode::Uart),
        [("PA08", "MCU_RX".into()), ("PA09", "MCU_TX".into())],
    );
}

#[test]
fn hslink_modes_use_the_v121_target_connector() {
    let mapping = |mode| {
        Board::Pro
            .pins(mode, Language::English, Some("1.2.1"))
            .into_iter()
            .map(|pin| (pin.signal, pin.pad, pin.location.label()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        mapping(Mode::Jtag),
        [
            ("TCK →", "PB11", "J1 · 9".into()),
            ("TMS →", "PA29", "J1 · 7".into()),
            ("TDI →", "PB13", "J1 · 5".into()),
            ("TDO ←", "PB12", "J1 · 13".into()),
            ("nRESET →", "PB15", "J1 · 15".into()),
            ("GND", "—", "J1 · 4".into()),
        ]
    );
    assert_eq!(
        mapping(Mode::Uart),
        [
            ("TXD →", "PA08", "J1 · 18".into()),
            ("RXD ←", "PA09", "J1 · 20".into()),
            ("GND", "—", "J1 · 4".into()),
        ]
    );
    assert_eq!(
        mapping(Mode::Power),
        [
            ("VTref ←", "PB08", "J1 · 1".into()),
            ("TVCC →", "—", "J1 · 2".into()),
            ("+5V OUT →", "—", "J1 · 19".into()),
            ("GND", "—", "J1 · 4".into()),
        ]
    );
}

#[test]
fn hslink_status_led_pin_matches_the_hardware_revision() {
    for (version, pad) in [
        (Some("1.0.0"), "PA02"),
        (Some("1.1.0"), "PA02"),
        (Some("1.2.0"), "PA07"),
        (Some("1.2.1"), "PA07"),
        (None, "—"),
    ] {
        let pins = Board::Pro.pins(Mode::Controls, Language::English, version);
        let rgb = pins
            .iter()
            .find(|pin| pin.location == Location::Other("D1"))
            .unwrap();
        assert_eq!(rgb.pad, pad);
    }
}

#[test]
fn lite_spi_lists_j5_spi0_and_j3_configuration_pins() {
    let pins = Board::Lite.pins(Mode::Spi, Language::English, None);
    let mapping: Vec<_> = pins
        .iter()
        .map(|pin| (pin.signal, pin.pad, pin.location.label()))
        .collect();
    assert_eq!(
        mapping,
        [
            ("SCK →", "PA05", "J5 · 5".to_owned()),
            ("MOSI →", "PA07", "J5 · 7".to_owned()),
            ("MISO ←", "PA06", "J5 · 9".to_owned()),
            ("CS# →", "PA04", "J5 · 13".to_owned()),
            ("CFG RESET# →", "PA31", "J3 · 11".to_owned()),
            ("CDONE ←", "PB11", "J3 · 13".to_owned()),
            ("GND", "—", "J5 · 4".to_owned()),
        ]
    );
}

#[test]
fn lite_boards_have_distinct_debug_and_spi_wiring() {
    let pins = |board: Board, mode| {
        board
            .pins(mode, Language::English, None)
            .into_iter()
            .map(|pin| (pin.pad, pin.location.label()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        pins(Board::Pro, Mode::Spi),
        [
            ("PB11", "J1 · 9".into()),
            ("PB13", "J1 · 5".into()),
            ("PB12", "J1 · 13".into()),
            ("PA29", "J1 · 7".into()),
            ("PB08", "J1 · 1".into()),
            ("—", "J1 · 4".into())
        ]
    );
    assert!(pins(Board::AkaLink, Mode::Spi).is_empty());
    assert!(pins(Board::AkaLink, Mode::Jtag).contains(&("PA27", "J103 · 9".into())));
    assert!(pins(Board::AkaLink, Mode::Uart).contains(&("PA08", "J103 · 5".into())));
}
