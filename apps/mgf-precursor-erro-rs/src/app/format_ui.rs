// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Shared surface styles, numeric and compliance formatters, and compliance grid.

use dioxus::prelude::*;
use mgf_analysis_core::{ErrorBucket, PrecursorStats, usize_to_f64};
use ui::{ColorScheme, Radius, Spacing, StyleBuilder, Typography};

use crate::plotting::tolerance_step_color;

pub(super) fn surface_box() -> StyleBuilder {
    let light = ColorScheme::LIGHT;
    StyleBuilder::new()
        .padding(Spacing::LG)
        .property_fmt("border", format_args!("1px solid {}", light.border))
        .border_radius(Radius::MD)
        .background_color(light.surface)
}

/// Banner tinted from one of the [`ColorScheme`] status colors.
pub(super) fn banner_style(tone: &str, margin_top: &str) -> String {
    let light = ColorScheme::LIGHT;
    StyleBuilder::new()
        .property("margin-top", margin_top)
        .padding(Spacing::MD)
        .property_fmt(
            "border",
            format_args!("1px solid color-mix(in srgb, {tone} 24%, {})", light.border),
        )
        .border_radius(Radius::SM)
        .property_fmt(
            "background",
            format_args!("color-mix(in srgb, {tone} 4%, {})", light.surface),
        )
        .color(tone)
        .font_size(Typography::UI)
        .build()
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

/// Palette swatch: the plot color identifies the band without carrying text.
fn band_swatch_style(level: usize) -> String {
    StyleBuilder::new()
        .property("flex", "0 0 auto")
        .width("12px")
        .height("12px")
        .border_radius("4px")
        .property("background", &tolerance_step_color(level, 5))
        .build()
}

pub(super) fn compliance_grid(
    title: &str,
    subtitle: &str,
    mut label_for: impl FnMut(ErrorBucket) -> String,
) -> Element {
    let light = ColorScheme::LIGHT;
    let grid = StyleBuilder::new()
        .display("grid")
        .property(
            "grid-template-columns",
            "repeat(auto-fit, minmax(180px, 1fr))",
        )
        .property("gap", "16px 20px")
        .build();
    let band = StyleBuilder::new()
        .property_fmt("border-top", format_args!("1px solid {}", light.border))
        .property("padding-top", Spacing::SM)
        .build();
    let label_style = StyleBuilder::new()
        .display("flex")
        .align_items("center")
        .gap(Spacing::SM)
        .font_size(Typography::UI)
        .color(light.text2)
        .build();
    let figure_style = StyleBuilder::new()
        .font_family(Typography::MONO)
        .font_size(Typography::BODY)
        .color(light.text)
        .build();

    rsx! {
        div {
            style: surface_box().build(),
            h3 { style: heading_style("0 0 4px", "1rem", light.text), "{title}" }
            p { style: heading_style("0 0 16px", Typography::UI, light.text3), "{subtitle}" }
            div {
                style: grid,
                for bucket in ErrorBucket::ALL {
                    div { key: "{bucket.label()}", style: band.clone(),
                        div { style: label_style.clone(),
                            span { aria_hidden: "true", style: band_swatch_style(bucket.severity_level()) }
                            "{bucket.label()}"
                        }
                        div { style: figure_style.clone(), "{label_for(bucket)}" }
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

        assert!(
            band_swatch_style(0).contains(&tolerance_step_color(0, 5)),
            "swatch must use the plot palette color of its band"
        );
    }
}
