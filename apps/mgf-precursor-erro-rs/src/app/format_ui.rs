// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Shared surface styles, numeric and compliance formatters, and compliance grid.

use dioxus::prelude::*;
use mgf_analysis_core::{ErrorBucket, PrecursorStats, RecalibrationStats, usize_to_f64};
use ui::StyleBuilder;

use crate::plotting::tolerance_step_color;

pub(super) fn surface_box(margin_top: &str, padding: &str, radius: &str) -> StyleBuilder {
    StyleBuilder::new()
        .property("margin-top", margin_top)
        .padding(padding)
        .border("1px solid #e2e8f0")
        .border_radius(radius)
        .property(
            "background",
            "linear-gradient(180deg, #ffffff 0%, #f8fafc 100%)",
        )
}

pub(super) fn alert_banner_style(border: &str, bg: &str, fg: &str, margin_top: &str) -> String {
    let mut sb = StyleBuilder::new()
        .padding("0.75rem 0.9rem")
        .border(border)
        .border_radius("10px")
        .property("background", bg)
        .color(fg)
        .font_size("0.88rem");
    if !margin_top.is_empty() {
        sb = sb.property("margin-top", margin_top);
    }
    sb.build()
}

pub(super) fn error_banner_style(margin_top: &str) -> String {
    alert_banner_style("1px solid #fecaca", "#fef2f2", "#991b1b", margin_top)
}

pub(super) fn heading_style(margin: &str, size: &str, color: &str) -> String {
    StyleBuilder::new()
        .margin(margin)
        .font_size(size)
        .color(color)
        .build()
}

pub(super) fn fmt_num(val: f64) -> String {
    if val.is_finite() {
        format!("{val:.4}")
    } else {
        "n/a".to_owned()
    }
}

fn fmt_count_pct(count: usize, total: usize) -> String {
    let pct = if total == 0 {
        0.0
    } else {
        (usize_to_f64(count) / usize_to_f64(total)) * 100.0
    };
    format!("{count} ({pct:.1}%)")
}

pub(super) fn fmt_bucket_cumul(
    stats: &PrecursorStats,
    bucket: ErrorBucket,
    total: usize,
) -> String {
    fmt_count_pct(stats.cumulative_bucket_count(bucket), total)
}

pub(super) fn fmt_recalibration_bucket(diag: &RecalibrationStats, bucket: ErrorBucket) -> String {
    let (series, cutoff, above) = match bucket {
        ErrorBucket::Within0_1Mda => (&diag.error_da_after, 0.1e-3, false),
        ErrorBucket::Within0_5Mda => (&diag.error_da_after, 0.5e-3, false),
        ErrorBucket::Within1Mda => (&diag.error_da_after, 1.0e-3, false),
        ErrorBucket::Within5Mda => (&diag.error_da_after, 5.0e-3, false),
        ErrorBucket::Above5Mda => (&diag.error_da_after, 5.0e-3, true),
        ErrorBucket::Within0_5Ppm => (&diag.error_ppm_after, 0.5, false),
        ErrorBucket::Within1Ppm => (&diag.error_ppm_after, 1.0, false),
        ErrorBucket::Within5Ppm => (&diag.error_ppm_after, 5.0, false),
        ErrorBucket::Within10Ppm => (&diag.error_ppm_after, 10.0, false),
        ErrorBucket::Above10Ppm => (&diag.error_ppm_after, 10.0, true),
    };
    let mut total = 0usize;
    let mut matched = 0usize;
    for &val in series {
        if !val.is_finite() {
            continue;
        }
        total += 1;
        let mag = val.abs();
        if (above && mag > cutoff) || (!above && mag <= cutoff) {
            matched += 1;
        }
    }
    fmt_count_pct(matched, total)
}

fn band_tile_style(level: usize) -> String {
    let tint = tolerance_step_color(level, 5);
    StyleBuilder::new()
        .padding("0.6rem 0.7rem")
        .border_radius("12px")
        .property_fmt("border", format_args!("1px solid {tint}"))
        .property("background", "#f8fafc")
        .color(&tint)
        .build()
}

pub(super) fn compliance_grid(
    title: &str,
    subtitle: &str,
    mut label_for: impl FnMut(ErrorBucket) -> String,
) -> Element {
    let outer = surface_box("1rem", "0.95rem 1rem", "16px")
        .box_shadow("0 10px 24px rgba(15, 23, 42, 0.06)")
        .build();
    let grid = StyleBuilder::new()
        .display("grid")
        .property(
            "grid-template-columns",
            "repeat(auto-fit, minmax(150px, 1fr))",
        )
        .gap("0.6rem")
        .build();
    let tile_label = StyleBuilder::new()
        .display("block")
        .font_size("0.8rem")
        .property("margin-bottom", "0.25rem")
        .build();
    let tile_val = StyleBuilder::new()
        .font_size("0.88rem")
        .font_weight("700")
        .build();

    rsx! {
        div {
            style: outer,
            h4 { style: heading_style("0 0 0.25rem", "0.95rem", "#0f172a"), "{title}" }
            p { style: heading_style("0 0 0.7rem", "0.84rem", "#64748b"), "{subtitle}" }
            div {
                style: grid,
                for bucket in ErrorBucket::ALL {
                    div { key: "{bucket.label()}", style: band_tile_style(bucket.severity_level()),
                        strong { style: tile_label.clone(), "{bucket.label()}" }
                        span { style: tile_val.clone(), "{label_for(bucket)}" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting_and_compliance_helpers_match_expected_labels() {
        assert_eq!(fmt_num(1.23456), "1.2346", "finite number rounds to 4 dp");
        assert_eq!(fmt_num(f64::NAN), "n/a", "NaN formats as n/a");
        assert_eq!(
            fmt_count_pct(0, 0),
            "0 (0.0%)",
            "zero total should avoid NaN percentage"
        );
        assert_eq!(
            fmt_count_pct(1, 4),
            "1 (25.0%)",
            "quarter ratio formats as 25.0%"
        );
        #[cfg(target_pointer_width = "64")]
        assert_eq!(
            fmt_count_pct(usize::MAX, usize::MAX),
            format!("{} (100.0%)", usize::MAX),
            "large identical counts should format as 100.0%"
        );

        let mut stats = PrecursorStats::default();
        stats.within_0_1_mda = 2;
        stats.within_0_5_mda = 3;
        stats.within_1_mda = 1;
        stats.within_5_mda = 2;
        stats.above_5_mda = 2;
        stats.within_0_5_ppm = 1;
        stats.within_1_ppm = 2;
        stats.within_5_ppm = 3;
        stats.within_10_ppm = 2;
        stats.above_10_ppm = 2;
        assert_eq!(
            fmt_bucket_cumul(&stats, ErrorBucket::Within0_5Mda, 10),
            "5 (50.0%)",
            "within 0.5 mDa should sum lower bands"
        );
        assert_eq!(
            fmt_bucket_cumul(&stats, ErrorBucket::Within10Ppm, 10),
            "8 (80.0%)",
            "within 10 ppm should sum lower bands"
        );
        assert_eq!(
            fmt_bucket_cumul(&stats, ErrorBucket::Above10Ppm, 10),
            "2 (20.0%)",
            "above 10 ppm should report tail bucket"
        );

        let mut diag = RecalibrationStats::default();
        diag.error_da_after = vec![0.0005, 0.002];
        diag.error_ppm_after = vec![4.0, 12.0];
        assert_eq!(
            fmt_recalibration_bucket(&diag, ErrorBucket::Within1Mda),
            "1 (50.0%)",
            "recalibrated within 1 mDa should count 1 of 2"
        );
        assert_eq!(
            fmt_recalibration_bucket(&diag, ErrorBucket::Above10Ppm),
            "1 (50.0%)",
            "recalibrated above 10 ppm should count 1 of 2"
        );
        assert!(
            band_tile_style(0).contains("border: 1px solid #"),
            "band tile style should include hex border color"
        );
    }
}
