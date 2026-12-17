// SPDX-License-Identifier: BSD-3-Clause

use crate::mission_control::{
    ViewExceptionField, ViewSnapshot, ViewStackFrame, ViewWidget, ViewWidgetKind,
};

pub(crate) fn json_number(value: Option<&serde_json::Value>) -> Option<f64> {
    let value = value?;
    value
        .as_f64()
        .or_else(|| value.as_i64().map(|value| value as f64))
        .or_else(|| value.as_u64().map(|value| value as f64))
}

pub(crate) fn json_optional_number(value: &serde_json::Value) -> Option<f64> {
    json_number(Some(value)).filter(|value| value.is_finite())
}

pub(crate) fn parse_color(value: &str) -> Option<[u8; 3]> {
    let value = value.strip_prefix('#')?;
    if value.len() != 6 {
        return None;
    }
    let parse = |offset| u8::from_str_radix(&value[offset..offset + 2], 16).ok();
    Some([parse(0)?, parse(2)?, parse(4)?])
}

pub(crate) fn signal_color(index: usize) -> [u8; 3] {
    const COLORS: [[u8; 3]; 8] = [
        [64, 149, 255],
        [255, 134, 76],
        [51, 196, 143],
        [210, 109, 255],
        [255, 205, 74],
        [66, 205, 220],
        [247, 101, 126],
        [151, 177, 209],
    ];
    COLORS[index % COLORS.len()]
}

pub(crate) fn parse_view_rows(layout: &serde_json::Value) -> Vec<Vec<ViewWidget>> {
    layout
        .get("rows")
        .and_then(serde_json::Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(serde_json::Value::as_array)
                .map(|row| row.iter().filter_map(parse_view_widget).collect::<Vec<_>>())
                .filter(|row| !row.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn parse_view_widget(widget: &serde_json::Value) -> Option<ViewWidget> {
    let kind = widget.get("kind").and_then(serde_json::Value::as_str)?;
    let signals = widget
        .get("signals")
        .and_then(serde_json::Value::as_array)
        .map(|signals| {
            signals
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    Some(ViewWidget {
        kind: match kind {
            "number" => ViewWidgetKind::Number,
            "gauge" => ViewWidgetKind::Gauge,
            "progress" => ViewWidgetKind::Progress,
            "bars" => ViewWidgetKind::Bars,
            "trend" => ViewWidgetKind::Trend,
            "waveform" => ViewWidgetKind::Waveform,
            "digital" => ViewWidgetKind::Digital,
            "xy" => ViewWidgetKind::Xy,
            "status" => ViewWidgetKind::Status,
            "table" => ViewWidgetKind::Table,
            "timeline" => ViewWidgetKind::Timeline,
            "events" => ViewWidgetKind::Events,
            "call_stack" => ViewWidgetKind::CallStack,
            "exception" => ViewWidgetKind::Exception,
            _ => ViewWidgetKind::Unknown,
        },
        title: widget
            .get("title")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
        signals,
        window_ms: widget
            .get("window_ms")
            .and_then(serde_json::Value::as_u64)
            .and_then(|value| u32::try_from(value).ok()),
        span: widget
            .get("span")
            .and_then(serde_json::Value::as_u64)
            .and_then(|value| u8::try_from(value).ok())
            .unwrap_or(1)
            .clamp(1, 4),
    })
}

pub(crate) fn parse_snapshot(value: &serde_json::Value) -> Option<ViewSnapshot> {
    if value.is_null() {
        return None;
    }
    Some(ViewSnapshot {
        core_id: value.get("core_id")?.as_str()?.to_owned(),
        stop_id: value.get("stop_id").and_then(serde_json::Value::as_u64),
        frames: value
            .get("frames")
            .and_then(serde_json::Value::as_array)
            .map(|frames| {
                frames
                    .iter()
                    .filter_map(|frame| {
                        Some(ViewStackFrame {
                            pc: frame.get("pc")?.as_str()?.to_owned(),
                            function: frame.get("function")?.as_str()?.to_owned(),
                            file: frame
                                .get("file")
                                .and_then(serde_json::Value::as_str)
                                .map(str::to_owned),
                            line: frame
                                .get("line")
                                .and_then(serde_json::Value::as_u64)
                                .and_then(|line| u32::try_from(line).ok()),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
        exception: value
            .get("exception")
            .and_then(serde_json::Value::as_array)
            .map(|fields| {
                fields
                    .iter()
                    .filter_map(|field| {
                        Some(ViewExceptionField {
                            label: field.get("label")?.as_str()?.to_owned(),
                            value: field.get("value")?.as_str()?.to_owned(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}
