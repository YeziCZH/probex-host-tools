// SPDX-License-Identifier: BSD-3-Clause

use eframe::egui::{
    vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
};

use super::{Board, Language, Location, Mode, Pin, CANVAS, MINT, TEXT, UART_LABEL};

const EDGE: Color32 = Color32::from_rgb(100, 121, 148);
const GOLD: Color32 = Color32::from_rgb(185, 157, 108);
const MASK: Color32 = Color32::from_rgb(16, 21, 28);
const SILK: Color32 = Color32::from_rgb(215, 224, 235);
const MUTED: Color32 = Color32::from_rgb(157, 177, 204);
const METAL: Color32 = Color32::from_rgb(181, 190, 200);
const METAL_SHADE: Color32 = Color32::from_rgb(110, 123, 140);
const SOCKET: Color32 = Color32::from_rgb(27, 34, 46);
const SHADOW: Color32 = Color32::from_rgb(12, 17, 26);

// Front-side geometry follows the SDK photographs of HPM5100EVK Rev B and
// HPM5300EVK Rev C. The inset maps the selected circuit or connector pins.
pub(super) fn draw(ui: &mut Ui, l: Language, board: Board, mode: Mode, pins: &[Pin]) {
    let onboard = board == Board::Onboard;
    let uart = mode == Mode::Uart;
    let width = ui.available_width();
    let scale = width.min(460.) / 432.;
    let (response, painter) = ui.allocate_painter(vec2(width, 398. * scale), Sense::hover());
    let origin = response.rect.center_top() - vec2(216. * scale, 0.);
    let p = |x, y| origin + vec2(x, y) * scale;
    let r = |x, y, w, h| Rect::from_min_max(p(x, y), p(x + w, y + h));
    let line = |points, color| painter.line_segment(points, Stroke::new(1.2 * scale, color));
    let label = |at, anchor, value: &str, size, color| {
        painter.text(at, anchor, value, FontId::proportional(size * scale), color);
    };
    let fill = |rect, radius: f32, color| painter.rect_filled(rect, radius * scale, color);
    let outline = |rect, radius: f32, color| {
        painter.rect_stroke(
            rect,
            radius * scale,
            Stroke::new(1.25 * scale, color),
            StrokeKind::Inside,
        );
    };
    let raised = |face: Rect, radius, depth, color, edge| {
        fill(face.translate(vec2(1.5, depth) * scale), radius, SHADOW);
        fill(face, radius, color);
        outline(face, radius, edge);
    };
    let dot = |at, radius: f32, color| painter.circle_filled(at, radius * scale, color);
    let lead = |from, to, color| painter.line_segment([from, to], Stroke::new(2.4 * scale, color));
    let through_hole = |at, color| {
        dot(at, 2.55, color);
        dot(at, 1.21, MASK);
    };
    let active = |location| pins.iter().any(|pin| pin.location == location);
    let pin_color = |location| if active(location) { MINT } else { GOLD };

    fill(response.rect, 6., CANVAS);
    label(p(18., 20.), Align2::LEFT_CENTER, board.name(), 14., TEXT);
    label(
        p(414., 20.),
        Align2::RIGHT_CENTER,
        l.t("TOP VIEW", "正面俯视"),
        11.,
        MUTED,
    );
    let body = r(29., 39., 383., 231.);
    fill(body.translate(vec2(2., 8.) * scale), 6., SHADOW);
    fill(
        body.translate(vec2(1., 4.) * scale),
        6.,
        Color32::from_rgb(52, 63, 81),
    );
    raised(body, 6., 2., Color32::from_rgb(34, 43, 56), EDGE);
    line(
        [p(35., 40.), p(405., 40.)],
        Color32::from_rgb(116, 132, 153),
    );
    for (x, y) in [(87., 60.), (326., 60.), (87., 247.), (326., 247.)] {
        dot(p(x, y + 1.5), 10.5, SHADOW);
        dot(p(x, y), 10., Color32::from_rgb(220, 193, 139));
        dot(p(x, y + 0.7), 7.8, Color32::from_rgb(140, 119, 80));
        dot(p(x, y), 6.2, CANVAS);
    }

    raised(
        r(12., 52., 45., 22.),
        3.,
        3.,
        GOLD,
        Color32::from_rgb(205, 184, 137),
    );
    fill(r(36., 52., 21., 22.), 3., Color32::from_rgb(170, 142, 92));
    line([p(15., 55.), p(52., 55.)], Color32::from_rgb(229, 207, 156));
    for x in [15., 20., 25., 30.] {
        line([p(x, 53.), p(x, 73.)], Color32::from_rgb(133, 110, 73));
    }
    label(p(48., 81.), Align2::CENTER_CENTER, "RF1", 9., MUTED);
    if onboard {
        for x in [34., 51., 65.] {
            for y in [96., 124.] {
                fill(r(x, y, 4.5, 5.5), 1., METAL_SHADE);
            }
        }
        fill(r(21., 103., 14., 20.), 2., METAL_SHADE);
        let housing = r(30., 99., 43., 28.);
        fill(housing, 3., SOCKET);
        outline(housing, 3., EDGE);
        label(
            p(79., 112.),
            Align2::LEFT_CENTER,
            l.t("J5 · Audio", "J5 · 耳机口"),
            9.8,
            SILK,
        );
    }

    let (j7_top, j7_count, j7_pitch) = if onboard {
        (142., 10, 11.)
    } else {
        (94., 16, 9.1)
    };
    let j7_height = (j7_count - 1) as f32 * j7_pitch + 10.;
    for index in 0..j7_count {
        let y = j7_top + 5. + index as f32 * j7_pitch;
        for (dy, tip, elbow, pad, color) in [
            (-2.1, 13., 39., 47., METAL_SHADE),
            (1.5, 6., 43., 55., METAL),
        ] {
            let y = y + dy;
            through_hole(p(pad, y), GOLD);
            lead(p(tip, y), p(elbow, y), color);
            lead(p(elbow, y), p(pad, y), color);
            dot(p(elbow, y), 1.6, color);
        }
    }
    raised(r(27., j7_top, 12., j7_height), 2., 2., SOCKET, EDGE);
    for index in 1..j7_count {
        let y = j7_top + index as f32 * j7_pitch;
        line([p(28., y), p(38., y)], MASK);
    }
    label(
        p(45., j7_top + j7_height + 8.),
        Align2::LEFT_CENTER,
        "J7",
        10.,
        MUTED,
    );
    ui.interact(
        r(6., j7_top, 53., j7_height),
        ui.id().with("motor-header"),
        Sense::hover(),
    )
    .on_hover_text(format!(
        "J7 · 2 × {j7_count} · {}",
        l.t("Right-angle motor header", "直角电机排针")
    ));

    raised(
        r(104., 231., if onboard { 55. } else { 76. }, 39.),
        3.,
        3.,
        Color32::from_rgb(54, 107, 86),
        Color32::from_rgb(88, 147, 114),
    );
    for n in 0..if onboard { 3 } else { 5 } {
        dot(p(114. + n as f32 * 13., 239.), 3., GOLD);
    }
    label(
        p(109., 259.),
        Align2::LEFT_CENTER,
        if onboard {
            "J9 · CAN"
        } else {
            "J9 · CAN / LIN"
        },
        10.,
        SILK,
    );

    let p1 = |n: u8| {
        p(
            104. + f32::from((n - 1) / 2) * 10.6,
            50. + f32::from(n % 2) * 10.,
        )
    };
    raised(r(97., 44., 216., 22.), 2., 2., MASK, SOCKET);
    for n in 1..=40 {
        dot(
            p1(n),
            1.9,
            if onboard {
                GOLD
            } else {
                pin_color(Location::P1(n))
            },
        );
    }
    outline(
        Rect::from_center_size(p1(1), vec2(7., 7.) * scale),
        0.,
        SILK,
    );
    label(p(100., 74.), Align2::LEFT_CENTER, "P1", 10., SILK);
    if uart && !onboard {
        outline(r(97., 44., 216., 22.), 3., MINT);
    }

    let chip = |x, y, size: f32, name, part| {
        for pin in 0..12 {
            let offset = 3. + pin as f32 * (size - 6.) / 11.;
            line([p(x - 3., y + offset), p(x + size + 3., y + offset)], GOLD);
            line([p(x + offset, y - 3.), p(x + offset, y + size + 3.)], GOLD);
        }
        raised(
            r(x, y, size, size),
            3.,
            3.,
            Color32::from_rgb(29, 35, 45),
            EDGE,
        );
        line([p(x + 4., y + 1.), p(x + size - 4., y + 1.)], METAL_SHADE);
        dot(p(x + 6., y + 6.), 1.8, MUTED);
        label(
            p(x + size / 2., y + size / 2. - 6.),
            Align2::CENTER_CENTER,
            part,
            8.8,
            MUTED,
        );
        label(
            p(x + size / 2., y + size / 2. + 7.),
            Align2::CENTER_CENTER,
            name,
            11.,
            SILK,
        );
    };
    if onboard {
        chip(157., 105., 63., "HPM5151", "U13");
        chip(308., 116., 32., "5301", "U12");
        fill(r(248., 132., 29., 22.), 2., MASK);
        label(p(262., 143.), Align2::CENTER_CENTER, "Flash", 8., MUTED);
        for y in [152., 158.] {
            fill(r(292., y, 9., 3.), 1., GOLD);
        }
    } else {
        chip(155., 91., 67., "HPM5361", "U1");
        chip(268., 105., 49., "FT2232HL", "U15");
        fill(r(216., 178., 22., 24.), 2., MASK);
    }
    for (x, y) in [
        (133., 111.),
        (131., 149.),
        (147., 187.),
        (232., 119.),
        (280., 180.),
        (355., 229.),
    ] {
        for offset in [0., 5., 10.] {
            fill(
                r(x + offset, y, 3., 6.),
                0.,
                Color32::from_rgb(103, 110, 120),
            );
        }
    }
    let (buttons, first_x, boot_x) = if onboard {
        (["RST", "WKUP", "KEY"], 169., 263.)
    } else {
        (["KEY", "RST", "WKUP"], 184., 273.)
    };
    for (i, name) in buttons.into_iter().enumerate() {
        let x = first_x + i as f32 * 29.;
        fill(r(x, 238., 19., 21.), 2., Color32::from_rgb(106, 116, 129));
        dot(p(x + 9.5, 248.5), 6.4, MASK);
        label(p(x + 9.5, 231.), Align2::CENTER_CENTER, name, 8.6, SILK);
    }
    fill(r(boot_x, 239., 29., 20.), 2., MASK);
    for y in [243., 251.] {
        fill(r(boot_x + 7., y, 12., 4.), 1., GOLD);
    }
    label(
        p(boot_x + 14., 232.),
        Align2::CENTER_CENTER,
        "BOOT",
        8.6,
        SILK,
    );

    let (jx, jumpers, cap_color) = if onboard {
        (
            352.,
            ["D_TRST", "D_TDI", "D_TMS", "D_TCK", "D_TDO"].map(Location::Other),
            Color32::from_rgb(54, 118, 176),
        )
    } else {
        (344., [3, 5, 7, 13, 9].map(Location::J2), MASK)
    };
    for (slot, location) in jumpers.into_iter().enumerate() {
        let y = 68. + slot as f32 * 20.;
        fill(r(jx, y, 13., 16.), 1.5, cap_color);
        dot(p(jx + 6.5, y + 5.), 1.8, pin_color(location));
        dot(p(jx + 6.5, y + 11.), 1.8, pin_color(location));
    }

    let (shroud, description) = if onboard {
        let shroud = r(375., 41., 36., 134.);
        raised(shroud, 3., 3., SOCKET, EDGE);
        fill(r(381., 46., 24., 124.), 2., MASK);
        fill(r(375., 96., 8., 22.), 1., MASK);
        for row in 0..10 {
            let y = 54. + row as f32 * 11.8;
            for x in [388., 399.] {
                fill(r(x - 1.25, y - 1.25, 2.5, 2.5), 0., METAL);
            }
        }
        label(p(370., 48.), Align2::RIGHT_CENTER, "J2", 10., SILK);
        (
            shroud,
            l.t(
                "J2 · 2 × 10 · External JTAG input",
                "J2 · 2 × 10 · 外部 JTAG 调试入口",
            ),
        )
    } else {
        for row in 0..10 {
            let y = 52. + row as f32 * 12.6;
            for (dy, x, n, idle) in [
                (-2., 368., row * 2 + 1, METAL_SHADE),
                (2.2, 373., row * 2 + 2, METAL),
            ] {
                let at = p(x, y + dy);
                through_hole(at, GOLD);
                lead(
                    at,
                    p(384., y + dy),
                    if active(Location::J2(n)) { MINT } else { idle },
                );
            }
        }
        let shroud = r(380., 40., 40., 136.);
        raised(shroud, 3., 3., SOCKET, EDGE);
        fill(r(407., 42., 11., 132.), 2., MASK);
        line([p(407., 44.), p(407., 172.)], METAL_SHADE);
        fill(r(408., 98., 12., 20.), 2., Color32::from_rgb(47, 57, 72));
        for y in [103., 112.] {
            lead(p(410., y), p(419., y), METAL);
        }
        label(p(367., 48.), Align2::RIGHT_CENTER, "J2", 10., SILK);
        (
            shroud,
            l.t(
                "J2 · 2 × 10 · Right-angle JTAG header",
                "J2 · 2 × 10 · 直角 JTAG 排针",
            ),
        )
    };
    ui.interact(shroud, ui.id().with("debug-header"), Sense::hover())
        .on_hover_text(description);

    let ports = if onboard {
        [
            (185., "J8 · ProbeX USB-C", UART_LABEL),
            (232., l.t("J1 · Target USB-C", "J1 · 目标 USB-C"), MUTED),
        ]
    } else {
        [
            (185., "J8 · FTDI USB-C", MUTED),
            (232., "J1 · ProbeX USB-C", UART_LABEL),
        ]
    };
    for (y, name, color) in ports {
        for dy in [2., 23.] {
            fill(r(376., y + dy, 10., 4.), 1., METAL_SHADE);
        }
        let shell = r(380., y, 37., 28.);
        fill(shell, 3., METAL);
        outline(shell, 3., METAL_SHADE);
        line([p(384., y + 3.), p(412., y + 3.)], SILK);
        let label_y = if y < 200. { y + 14. } else { y - 7. };
        label(p(374., label_y), Align2::RIGHT_CENTER, name, 10.5, color);
    }

    let (focus, radius, route) = match (onboard, uart) {
        (true, true) => (
            p(315., 141.),
            vec2(31., 31.),
            vec![p(295., 165.), p(295., 283.)],
        ),
        (true, false) => (
            p(337., 118.),
            vec2(43., 56.),
            vec![p(380., 118.), p(424., 118.), p(424., 283.), p(389., 283.)],
        ),
        (false, true) => (
            p(97., 55.),
            vec2(0., 0.),
            vec![
                p(97., 44.),
                p(97., 34.),
                p(8., 34.),
                p(8., 283.),
                p(24., 283.),
            ],
        ),
        (false, false) => (
            p(375., 108.),
            vec2(45., 72.),
            vec![p(420., 108.), p(424., 108.), p(424., 283.), p(389., 283.)],
        ),
    };
    let guide = MINT.gamma_multiply(0.5);
    painter.add(Shape::line(route, Stroke::new(1.2 * scale, guide)));
    if radius.x > 0. {
        painter.add(Shape::ellipse_stroke(
            focus,
            radius * scale,
            Stroke::new(1.6 * scale, MINT),
        ));
    }
    fill(r(12., 283., 408., 104.), 5., Color32::from_rgb(27, 39, 55));
    outline(r(12., 283., 408., 104.), 5., guide);
    let zoom_title = match (onboard, uart) {
        (true, true) => l.t("Onboard UART · U12 to target", "板内 UART · U12 到目标 MCU"),
        (true, false) => l.t("Onboard debug · U12 to target", "板内调试 · U12 到目标 MCU"),
        (false, true) => l.t("P1 · UART3 connector", "P1 · UART3 接线"),
        (false, false) => l.t("J2 · Debug connector", "J2 · 调试接线"),
    };
    label(p(24., 299.), Align2::LEFT_CENTER, zoom_title, 12., MINT);
    if onboard {
        label(
            p(408., 299.),
            Align2::RIGHT_CENTER,
            if uart { "R46 / R47" } else { "J6" },
            11.,
            MUTED,
        );
        for (i, pin) in pins.iter().enumerate() {
            let y = 320. + i as f32 * 17.;
            let signal = format!("{}  {}", pin.pad, pin.signal);
            label(p(25., y), Align2::LEFT_CENTER, &signal, 11., SILK);
            line([p(151., y), p(277., y)], MINT);
            for x in [151., 277.] {
                dot(p(x, y), 2.5, MINT);
            }
            fill(r(208., y - 3., 12., 6.), 1., GOLD);
            label(
                p(289., y),
                Align2::LEFT_CENTER,
                &pin.location.label(),
                11.,
                SILK,
            );
        }
        return;
    }

    let (count, pitch) = if uart { (40, 18.8) } else { (20, 39.7) };
    let zoom_pin = |n: u8| {
        let row = if uart { n % 2 } else { 1 - n % 2 };
        p(
            38. + f32::from((n - 1) / 2) * pitch,
            339. + 14. * f32::from(row),
        )
    };
    fill(r(26., 333., 379., 26.), 2., MASK);
    for n in 1..=count {
        let location = if uart {
            Location::P1(n)
        } else {
            Location::J2(n)
        };
        dot(zoom_pin(n), 3.2, pin_color(location));
    }
    outline(
        Rect::from_center_size(zoom_pin(1), vec2(10., 10.) * scale),
        0.,
        SILK,
    );
    label(
        p(38., if uart { 374. } else { 322. }),
        Align2::CENTER_CENTER,
        "1",
        10.,
        MUTED,
    );
    for pin in pins {
        let n = match pin.location {
            Location::J2(n) | Location::P1(n) => n,
            _ => continue,
        };
        let at = zoom_pin(n);
        let above = !uart && n % 2 != 0;
        let y = match (above, n % 4) {
            (true, 3) => 316.,
            (true, _) => 324.,
            _ => 374.,
        };
        let dx = match (uart, n) {
            (true, 7) => -17.,
            (true, 9) => 17.,
            _ => 0.,
        };
        let label_at = Pos2::new(at.x + dx * scale, p(0., y).y);
        let end = label_at + vec2(0., if above { 8. } else { -8. }) * scale;
        line([at, end], MINT);
        dot(at, 3.6, MINT);
        let signal = pin.signal.split_whitespace().next().unwrap_or(pin.signal);
        label(
            label_at,
            Align2::CENTER_CENTER,
            &format!("{signal} · {n}"),
            10.5,
            MINT,
        );
        ui.interact(
            Rect::from_center_size(at, vec2(15., 15.) * scale),
            ui.id().with(("evk-pin", n)),
            Sense::hover(),
        )
        .on_hover_text(format!(
            "{}  {}  {}",
            pin.signal,
            pin.pad,
            pin.location.label()
        ));
    }
}
