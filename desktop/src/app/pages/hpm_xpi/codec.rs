// SPDX-License-Identifier: BSD-3-Clause

use super::super::super::Language;

pub(super) const XPI_NOR_OPTION_TAG: u32 = 0xFCF90;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DecodedXpiOptions {
    pub tag: u32,
    pub words: u8,
    pub freq_opt: u8,
    pub misc: u8,
    pub dummy_cycles: u8,
    pub quad_enable_seq: u8,
    pub cmd_pads_after_init: u8,
    pub cmd_pads_after_por: u8,
    pub probe_type: u8,
    pub drive_strength: u8,
    pub connection_sel: u8,
    pub pin_group_sel: u8,
    pub io_voltage: u8,
    pub header_reserved: u8,
    option1_reserved: u16,
}

impl DecodedXpiOptions {
    pub(super) fn from_words(header: u32, option0: u32, option1: u32) -> Self {
        Self {
            tag: header >> 12,
            header_reserved: ((header >> 4) & 0xFF) as u8,
            words: (header & 0xF) as u8,
            freq_opt: (option0 & 0xF) as u8,
            misc: ((option0 >> 4) & 0xF) as u8,
            dummy_cycles: ((option0 >> 8) & 0xFF) as u8,
            quad_enable_seq: ((option0 >> 16) & 0xF) as u8,
            cmd_pads_after_init: ((option0 >> 20) & 0xF) as u8,
            cmd_pads_after_por: ((option0 >> 24) & 0xF) as u8,
            probe_type: ((option0 >> 28) & 0xF) as u8,
            drive_strength: (option1 & 0xFF) as u8,
            connection_sel: ((option1 >> 8) & 0xF) as u8,
            pin_group_sel: ((option1 >> 12) & 0xF) as u8,
            io_voltage: ((option1 >> 16) & 0xF) as u8,
            option1_reserved: ((option1 >> 20) & 0xFFF) as u16,
        }
    }

    pub(super) fn to_words(self) -> (u32, u32, u32) {
        let header =
            (self.tag << 12) | (u32::from(self.header_reserved) << 4) | u32::from(self.words & 0xF);
        let option0 = u32::from(self.freq_opt & 0xF)
            | (u32::from(self.misc & 0xF) << 4)
            | (u32::from(self.dummy_cycles) << 8)
            | (u32::from(self.quad_enable_seq & 0xF) << 16)
            | (u32::from(self.cmd_pads_after_init & 0xF) << 20)
            | (u32::from(self.cmd_pads_after_por & 0xF) << 24)
            | (u32::from(self.probe_type & 0xF) << 28);
        let option1 = u32::from(self.drive_strength)
            | (u32::from(self.connection_sel & 0xF) << 8)
            | (u32::from(self.pin_group_sel & 0xF) << 12)
            | (u32::from(self.io_voltage & 0xF) << 16)
            | (u32::from(self.option1_reserved & 0xFFF) << 20);
        (header, option0, option1)
    }

    pub(super) fn header_valid(self) -> bool {
        self.tag == XPI_NOR_OPTION_TAG && self.header_reserved == 0 && matches!(self.words, 1 | 2)
    }

    pub(super) fn option1_active(self) -> bool {
        self.words >= 2
    }
}

pub(super) fn freq_label(l: Language, opt: u8) -> String {
    match opt {
        0 => l.t("Default", "默认").to_owned(),
        1 => l.t("30 MHz (Safe)", "30 MHz（安全）").to_owned(),
        2 => "50 MHz".to_owned(),
        3 => "66 MHz".to_owned(),
        4 => "80 MHz".to_owned(),
        5 => "104 MHz".to_owned(),
        6 => "120 MHz".to_owned(),
        7 => "133 MHz".to_owned(),
        8 => "166 MHz".to_owned(),
        9 => "200 MHz".to_owned(),
        n => format!("SoC #{n}"),
    }
}

pub(super) fn probe_label(opt: u8) -> String {
    match opt {
        0 => "SFDP SDR".to_owned(),
        1 => "SFDP DDR".to_owned(),
        2 => "Quad Read (0xEB)".to_owned(),
        3 => "Dual Read (0xBB)".to_owned(),
        4 => "HyperBus 1.8 V".to_owned(),
        5 => "HyperBus 3.0 V".to_owned(),
        6 => "OctaBus DDR".to_owned(),
        7 => "OctaBus SDR".to_owned(),
        8 => "Xccela DDR".to_owned(),
        9 => "Xccela SDR".to_owned(),
        10 => "EcoXiP DDR".to_owned(),
        11 => "EcoXiP SDR".to_owned(),
        n => format!("Mode #{n}"),
    }
}

pub(super) fn quad_enable_label(l: Language, opt: u8) -> String {
    match opt {
        0 => l.t("Auto / Ignore", "自动 / 忽略").to_owned(),
        1 => "SR1 Bit 6".to_owned(),
        2 => "SR2 Bit 1".to_owned(),
        3 => "SR2 Bit 7".to_owned(),
        4 => "SR2 Bit 1 (0x31)".to_owned(),
        n => format!("QE #{n}"),
    }
}

pub(super) fn pads_label(opt: u8) -> &'static str {
    match opt {
        0 => "1-pad",
        1 => "2-pad",
        2 => "4-pad",
        3 => "8-pad",
        _ => "Custom",
    }
}

pub(super) fn misc_label(l: Language, opt: u8) -> String {
    match opt {
        0 => l.t("Default", "默认").to_owned(),
        1 => l.t("SPI only", "仅 SPI").to_owned(),
        2 => l.t("Internal loopback", "内部回环").to_owned(),
        3 => l.t("External DQS", "外部 DQS").to_owned(),
        n => format!("Misc #{n}"),
    }
}

pub(super) fn connection_label(opt: u8) -> String {
    match opt {
        0 => "Port A · CS0".to_owned(),
        1 => "Port B · CS0".to_owned(),
        2 => "Port A+B · CS0".to_owned(),
        3 => "Port A · CS0+CS1".to_owned(),
        4 => "Port B · CS0+CS1".to_owned(),
        n => format!("Conn #{n}"),
    }
}

pub(super) fn pin_group_label(l: Language, opt: u8) -> String {
    match opt {
        0 => l.t("Group 1 (Primary)", "第 1 组（主引脚）").to_owned(),
        1 => l.t("Group 2 (Secondary)", "第 2 组（备选引脚）").to_owned(),
        n => format!("Group #{}", n + 1),
    }
}

pub(super) fn io_voltage_label(opt: u8) -> String {
    match opt {
        0 => "3.0 V".to_owned(),
        1 => "1.8 V".to_owned(),
        n => format!("IO #{n}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_and_reencodes_official_hpm_board_option_words() {
        // hpm5100evk / hpm5300evk: 2 words, 104 MHz SFDP SDR, Port A CS0, Pin Group 2, 3.0 V
        let evk = DecodedXpiOptions::from_words(0xFCF9_0002, 0x0000_0005, 0x0000_1000);
        assert!(evk.header_valid());
        assert!(evk.option1_active());
        assert_eq!(evk.freq_opt, 5);
        assert_eq!(evk.probe_type, 0);
        assert_eq!(evk.connection_sel, 0);
        assert_eq!(evk.pin_group_sel, 1);
        assert_eq!(evk.io_voltage, 0);
        assert_eq!(evk.to_words(), (0xFCF9_0002, 0x0000_0005, 0x0000_1000));

        // hpm6750rd: 2 words, 133 MHz SFDP SDR, Port B CS0, Pin Group 1
        let rd = DecodedXpiOptions::from_words(0xFCF9_0002, 0x0000_0007, 0x0000_0100);
        assert!(rd.header_valid());
        assert_eq!(rd.freq_opt, 7);
        assert_eq!(rd.connection_sel, 1);
        assert_eq!(rd.pin_group_sel, 0);
        assert_eq!(rd.to_words(), (0xFCF9_0002, 0x0000_0007, 0x0000_0100));

        // hpm6750evk: 1 word, 133 MHz SFDP SDR, Option 1 inactive
        let hpm6750 = DecodedXpiOptions::from_words(0xFCF9_0001, 0x0000_0007, 0x0000_0000);
        assert!(hpm6750.header_valid());
        assert!(!hpm6750.option1_active());
        assert_eq!(hpm6750.to_words(), (0xFCF9_0001, 0x0000_0007, 0x0000_0000));

        // Invalid header tag or word count
        assert!(!DecodedXpiOptions::from_words(0x1234_0001, 0, 0).header_valid());
        assert!(!DecodedXpiOptions::from_words(0xFCF9_0003, 0, 0).header_valid());
    }

    #[test]
    fn roundtrips_all_xpi_option_bitfields_losslessly() {
        let mut opts = DecodedXpiOptions::from_words(0xFCF9_0002, 0, 0);
        opts.freq_opt = 8;
        opts.misc = 3;
        opts.dummy_cycles = 10;
        opts.quad_enable_seq = 4;
        opts.cmd_pads_after_init = 2;
        opts.cmd_pads_after_por = 1;
        opts.probe_type = 6;
        opts.drive_strength = 42;
        opts.connection_sel = 2;
        opts.pin_group_sel = 1;
        opts.io_voltage = 1;
        let (h, o0, o1) = opts.to_words();
        assert_eq!(DecodedXpiOptions::from_words(h, o0, o1), opts);
    }
}
