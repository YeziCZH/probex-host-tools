// SPDX-License-Identifier: BSD-3-Clause

use eframe::egui::{self, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind, Ui};

use super::{Language, Location, Pin, CANVAS, MINT, TEXT, UART_LABEL};

const SILK: Color32 = Color32::from_rgb(246, 224, 234);
const GOLD: Color32 = Color32::from_rgb(237, 201, 151);
const MASK: Color32 = Color32::from_rgb(41, 27, 43);
const EDGE: Color32 = Color32::from_rgb(188, 111, 140);
const COPPER: Color32 = Color32::from_rgb(166, 86, 118);
const PCB: Color32 = Color32::from_rgb(126, 58, 85);
const MUTED: Color32 = Color32::from_rgb(147, 163, 187);

// Connector and component locations were checked against the HSLink-hardware
// HSLinkPro_v1.2.1 PCB and schematic. J1's two rows are shown by pin number
// in a separate inset because the actual connector faces out of the board.
pub(super) fn draw(ui: &mut Ui, l: Language, pins: &[Pin]) {
    let width = ui.available_width();
    let scale = width / 428.;
    let (area, painter) = ui.allocate_painter(vec2(width, 298. * scale), Sense::hover());
    let p = |x: f32, y: f32| area.rect.min + vec2(x, y) * scale;
    let r = |x, y, w, h| Rect::from_min_max(p(x, y), p(x + w, y + h));
    let label = |x, y, value, size, color| {
        painter.text(
            p(x, y),
            Align2::LEFT_CENTER,
            value,
            FontId::proportional(size * scale),
            color,
        );
    };
    let active = |loc| pins.iter().any(|pin| pin.location == loc);

    painter.rect_filled(area.rect, 5., CANVAS);
    for x in (8..428).step_by(12) {
        for y in (7..298).step_by(12) {
            painter.circle_filled(p(x as f32, y as f32), 0.65, Color32::from_rgb(42, 55, 74));
        }
    }

    label(19., 19., l.t("TOP VIEW", "正面俯视"), 12., TEXT);
    let body = r(43., 36., 166., 223.);
    painter.rect_filled(
        body.translate(vec2(0., 4. * scale)),
        12.,
        Color32::from_rgb(11, 14, 26),
    );
    painter.rect(
        body,
        12.,
        PCB,
        Stroke::new(1.2_f32, EDGE),
        StrokeKind::Inside,
    );
    painter.rect_filled(r(42., 118., 31., 60.), 0., CANVAS);
    painter.add(egui::Shape::line(
        vec![p(43., 118.), p(72., 118.), p(72., 178.), p(43., 178.)],
        Stroke::new(1_f32, EDGE),
    ));

    // Copper fan-out, main package and the translator footprints along J1.
    for row in 0..10 {
        let y = 72. + row as f32 * 16.2;
        let via = (row % 4) as f32 * 5.;
        painter.add(egui::Shape::line(
            vec![
                p(130., 129. + row as f32 * 4.),
                p(158. + via, 129. + row as f32 * 4.),
                p(180., y),
                p(200., y),
            ],
            Stroke::new(0.9_f32, COPPER),
        ));
        painter.rect_filled(r(171. + via, y - 3., 7., 6.), 1., MASK);
    }
    for (x, y, w, h) in [
        (57., 55., 14., 12.),
        (75., 82., 16., 14.),
        (101., 71., 8., 7.),
        (88., 113., 10., 15.),
        (89., 186., 13., 11.),
        (158., 203., 16., 11.),
        (58., 201., 11., 8.),
        (142., 232., 15., 11.),
    ] {
        painter.rect_filled(r(x, y, w, h), 2., MASK);
    }
    for index in 0..10 {
        let off = index as f32 * 3.1;
        for (x, y, w, h) in [
            (109. + off, 125., 1.5, 7.),
            (109. + off, 163., 1.5, 7.),
            (101., 133. + off, 7., 1.5),
            (138., 133. + off, 7., 1.5),
        ] {
            painter.rect_filled(r(x, y, w, h), 0., GOLD);
        }
    }
    painter.rect_filled(r(106., 130., 34., 35.), 2., MASK);
    painter.circle_filled(p(110., 134.), 1.2 * scale, SILK);
    label(110., 149., "5301", 10.5, SILK);
    label(95., 57., "HSLink Pro", 15., SILK);
    label(95., 75., l.t("v1.2.1 layout", "v1.2.1 参考布局"), 11., SILK);

    painter.rect(
        r(19., 121., 47., 55.),
        5.,
        Color32::from_rgb(151, 166, 185),
        Stroke::new(1_f32, TEXT),
        StrokeKind::Inside,
    );
    painter.rect_filled(r(19., 127., 11., 43.), 4., Color32::from_rgb(59, 69, 88));
    label(19., 108., "J2 · USB-C", 12., TEXT);
    label(35., 150., "J2", 11., CANVAS);

    let rgb = if active(Location::Other("D1")) {
        MINT
    } else {
        SILK
    };
    painter.rect(
        r(169., 142., 13., 13.),
        2.,
        MASK,
        Stroke::new(1_f32, rgb),
        StrokeKind::Inside,
    );
    painter.circle_filled(p(175.5, 148.5), 3. * scale, rgb);
    label(148., 169., "D1 · RGB", 10., rgb);

    let bl = if active(Location::Other("SW1 · BL")) {
        MINT
    } else {
        SILK
    };
    painter.rect(
        r(123., 191., 18., 13.),
        2.,
        MASK,
        Stroke::new(1_f32, bl),
        StrokeKind::Inside,
    );
    painter.circle_filled(p(132., 197.5), 2.8 * scale, bl);
    label(116., 215., "SW1 · BL", 10., bl);
    for n in 1..=4 {
        let color = if active(Location::J3(n)) { MINT } else { GOLD };
        let contact = p(71. - f32::from(n - 1) * 8., 231.);
        painter.circle_filled(contact, 2.8 * scale, color);
        if n == 1 {
            painter.rect_stroke(
                Rect::from_center_size(contact, vec2(8., 8.) * scale),
                0.,
                Stroke::new(1_f32, color),
                StrokeKind::Outside,
            );
        }
    }
    label(60., 246., "J3 · ISP", 10., SILK);

    // J1 is an edge-mounted, side-facing connector. The inset shows its
    // logical numbering rather than projecting the rear row onto the PCB.
    painter.rect(
        r(198., 63., 35., 176.),
        4.,
        MASK,
        Stroke::new(1_f32, MUTED),
        StrokeKind::Inside,
    );
    for position in 0..10 {
        let y = 72. + position as f32 * 17.5;
        painter.rect_filled(r(200., y - 2., 11., 4.), 1., GOLD);
    }
    painter.line_segment([p(232., 151.), p(244., 151.)], Stroke::new(1_f32, MUTED));

    label(
        251.,
        19.,
        l.t("J1 · 20-pin target connector", "J1 · 20 针目标接口"),
        12.,
        TEXT,
    );
    painter.rect(
        r(246., 36., 169., 223.),
        6.,
        Color32::from_rgb(23, 36, 54),
        Stroke::new(1_f32, Color32::from_rgb(61, 80, 105)),
        StrokeKind::Inside,
    );
    painter.line_segment(
        [p(331., 44.), p(331., 251.)],
        Stroke::new(1_f32, Color32::from_rgb(61, 80, 105)),
    );

    let names = [
        "VTref",
        "TVCC",
        "nTRST",
        "GND",
        "TDI",
        "GND",
        "TMS/SWDIO",
        "GND",
        "TCK/SWCLK",
        "GND",
        "NC",
        "GND",
        "TDO",
        "DTR",
        "nRESET",
        "RTS",
        "NC",
        "TXD",
        "+5V OUT",
        "RXD",
    ];
    for (index, name) in names.into_iter().enumerate() {
        let number = index as u8 + 1;
        let location = Location::J1(number);
        let selected = pins.iter().find(|pin| pin.location == location);
        let color = if selected.is_some() {
            MINT
        } else {
            match number {
                1 | 2 | 19 => GOLD,
                18 | 20 => UART_LABEL,
                3 | 11 | 14 | 16 | 17 => MUTED,
                _ => TEXT,
            }
        };
        let x = if index % 2 == 0 { 251. } else { 333. };
        let y = 51. + (index / 2) as f32 * 21.4;
        if selected.is_some() {
            painter.rect_filled(r(x, y - 9., 77., 18.), 3., Color32::from_rgb(32, 69, 74));
        }
        if number == 1 {
            painter.rect_stroke(
                r(x + 1., y - 7., 14., 14.),
                1.,
                Stroke::new(1_f32, color),
                StrokeKind::Inside,
            );
        }
        painter.text(
            p(x + 8., y),
            Align2::CENTER_CENTER,
            number.to_string(),
            FontId::monospace(9.5 * scale),
            color,
        );
        let display_name = selected.map_or(name, |pin| {
            pin.signal
                .strip_suffix(" →")
                .or_else(|| pin.signal.strip_suffix(" ←"))
                .or_else(|| pin.signal.strip_suffix(" ↔"))
                .unwrap_or(pin.signal)
        });
        label(x + 19., y, display_name, 10.2, color);
        let tip = match selected {
            Some(pin) => format!("{}   {}   {}", location.label(), pin.signal, pin.pad),
            None => format!("{}   {name}", location.label()),
        };
        ui.interact(
            r(x, y - 9., 77., 18.),
            ui.id().with(("hslink-j1", number)),
            Sense::hover(),
        )
        .on_hover_text(tip);
    }

    painter.circle_filled(p(23., 279.), 3.8 * scale, MINT);
    label(33., 279., l.t("Selected function", "当前功能"), 11., TEXT);
    painter.circle_filled(p(157., 279.), 3.8 * scale, UART_LABEL);
    label(167., 279., "UART2", 11., TEXT);
    painter.circle_filled(p(253., 279.), 3.8 * scale, GOLD);
    label(263., 279., l.t("Voltage & power", "电压与供电"), 11., TEXT);
}
