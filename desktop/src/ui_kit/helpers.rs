// SPDX-License-Identifier: BSD-3-Clause

use super::*;

pub fn selected_clock(setting: u32, clocks: &[u32]) -> Option<u32> {
    if setting != 0 && clocks.contains(&setting) {
        return Some(setting);
    }
    clocks
        .iter()
        .copied()
        .filter(|&hz| hz > 0 && hz <= 1_000_000)
        .max()
        .or_else(|| clocks.iter().copied().filter(|&hz| hz > 0).min())
}

pub fn clock_selector(
    ui: &mut egui::Ui,
    id: &str,
    setting: &mut u32,
    clocks: &[u32],
    automatic: &str,
) {
    if !clocks.is_empty() && !clocks.contains(setting) {
        *setting = 0;
    }
    let label = match *setting {
        _ if clocks.is_empty() => "—".into(),
        0 => automatic.into(),
        hz => crate::shared::form::clock_label(hz),
    };
    ui.add_enabled_ui(!clocks.is_empty(), |ui| {
        egui::ComboBox::from_id_salt(id)
            .selected_text(label)
            .show_ui(ui, |ui| {
                ui.selectable_value(setting, 0, automatic);
                for &hz in clocks.iter().filter(|&&hz| hz != 0) {
                    ui.selectable_value(setting, hz, crate::shared::form::clock_label(hz));
                }
            });
    });
}

pub fn clock_range(minimum: u32, maximum: u32) -> Vec<u32> {
    if minimum == 0 || minimum > maximum {
        return Vec::new();
    }
    let mut clocks = vec![minimum, maximum];
    clocks.extend(
        [
            100_000, 500_000, 1_000_000, 2_000_000, 4_000_000, 8_000_000, 12_000_000, 24_000_000,
            48_000_000,
        ]
        .into_iter()
        .filter(|rate| (minimum..=maximum).contains(rate)),
    );
    clocks.sort_unstable();
    clocks.dedup();
    clocks
}

#[cfg(test)]
mod clock_tests {
    use super::*;

    #[test]
    fn clock_choices_respect_the_probe_range_and_have_a_valid_fallback() {
        let clocks = clock_range(200_000, 2_500_000);
        assert_eq!(clocks, [200_000, 500_000, 1_000_000, 2_000_000, 2_500_000]);
        assert_eq!(selected_clock(0, &clocks), Some(1_000_000));
        assert_eq!(selected_clock(2_500_000, &clocks), Some(2_500_000));
        assert_eq!(selected_clock(3_000_000, &clocks), Some(1_000_000));
        assert_eq!(selected_clock(0, &[4_000_000, 2_000_000]), Some(2_000_000));
        assert_eq!(selected_clock(0, &[0]), None);
    }
}

const COPY_FEEDBACK_SECONDS: f64 = 1.5;

fn copy_feedback_visible(now: f64, last_copy: Option<f64>) -> bool {
    last_copy.is_some_and(|last| now >= last && now - last < COPY_FEEDBACK_SECONDS)
}

pub fn copy_button(ui: &mut Ui, id: &str, label: &str, copied: &str, text: &str) -> egui::Response {
    let key = ui.make_persistent_id(("copy", id));
    let now = ui.input(|input| input.time);
    let last_copy = ui.data(|data| data.get_temp::<f64>(key));
    let showing = copy_feedback_visible(now, last_copy);
    let response = ui.button(if showing { copied } else { label });
    if response.clicked() {
        ui.ctx().copy_text(text.to_owned());
        ui.data_mut(|data| data.insert_temp(key, now));
        ui.ctx()
            .request_repaint_after_secs(COPY_FEEDBACK_SECONDS as f32);
    }
    response
}

#[cfg(test)]
mod copy_tests {
    use super::*;

    #[test]
    fn copy_feedback_last_for_one_and_a_half_seconds() {
        assert!(!copy_feedback_visible(5., None));
        assert!(copy_feedback_visible(5., Some(5.)));
        assert!(copy_feedback_visible(6.49, Some(5.)));
        assert!(!copy_feedback_visible(6.5, Some(5.)));
    }
}
