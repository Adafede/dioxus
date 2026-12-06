// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

use super::*;

#[test]
fn color_scheme_light_has_values() {
    assert_ne!(ColorScheme::LIGHT.accent, "");
    assert_ne!(ColorScheme::LIGHT.accent, ColorScheme::DARK.accent);
    assert_ne!(ColorScheme::LIGHT.bg, ColorScheme::DARK.bg);
    assert_ne!(ColorScheme::LIGHT.surface, ColorScheme::DARK.surface);
    assert_ne!(
        ColorScheme::LIGHT.surface,
        ColorScheme::LIGHT.surface2,
        "LIGHT surface2 must differ from LIGHT surface for drag-hover states"
    );
    assert_ne!(
        ColorScheme::DARK.surface,
        ColorScheme::DARK.surface2,
        "DARK surface2 must differ from DARK surface for drag-hover states"
    );
    assert_ne!(ColorScheme::LIGHT.text, ColorScheme::DARK.text);
    assert!(!Spacing::XL.is_empty(), "spacing scale should be non-empty");
    assert!(!Shadow::MD.is_empty(), "shadow tokens should be non-empty");
    assert!(
        !Typography::SANS.is_empty(),
        "font stack should be non-empty"
    );
    assert!(
        !Interaction::TRANSITION_DEFAULT.is_empty(),
        "transition token should be non-empty"
    );
}

#[test]
fn style_builder_creates_valid_css() {
    let style = StyleBuilder::new()
        .color("#fff")
        .padding(Spacing::LG)
        .border_radius(Radius::MD)
        .build();

    assert_eq!(style, "color: #fff; padding: 20px; border-radius: 10px");
}

#[test]
fn style_builder_multiple_properties() {
    let builder = StyleBuilder::new()
        .display("flex")
        .flex("1 1 auto")
        .flex_direction("column")
        .flex_wrap("wrap")
        .gap(Spacing::MD)
        .align_items("center")
        .justify_content("space-between")
        .background_color(ColorScheme::LIGHT.bg)
        .margin("0")
        .border("1px solid #000")
        .border_bottom("2px solid #111")
        .border_left("4px solid #222")
        .font_size(Typography::BODY)
        .font_family(Typography::SANS)
        .font_weight("600")
        .line_height(Typography::LINE_HEIGHT)
        .text_align("left")
        .width("100%")
        .height("40px")
        .min_height("30px")
        .box_shadow(Shadow::XS)
        .transition(Interaction::TRANSITION_DEFAULT)
        .opacity("0.9")
        .text_decoration("none")
        .cursor("pointer");

    let displayed = builder.to_string();
    let style = builder.build();
    assert_eq!(displayed, style);
    assert_eq!(
        style.split("; ").count(),
        25,
        "Should have 25 CSS properties"
    );
    assert!(style.contains("flex: 1 1 auto"), "missing flex: {style}");
    assert!(
        style.contains("border-left: 4px solid #222"),
        "missing border-left: {style}"
    );
    assert!(style.contains("cursor: pointer"), "missing cursor: {style}");
    assert_eq!(StyleBuilder::default().build(), "");
    assert!(
        Theme::Light.colors() == ColorScheme::LIGHT
            && Theme::Dark.colors() == ColorScheme::DARK
            && Theme::Light.card_shadow() != Theme::Dark.card_shadow(),
        "Theme variants should map to light/dark palettes and shadows"
    );
}

fn srgb_to_linear(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn parse_hex_color(hex: &str) -> Option<(u8, u8, u8)> {
    let raw = hex.strip_prefix('#')?;
    if raw.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(raw.get(0..2)?, 16).ok()?;
    let g = u8::from_str_radix(raw.get(2..4)?, 16).ok()?;
    let b = u8::from_str_radix(raw.get(4..6)?, 16).ok()?;
    Some((r, g, b))
}

fn relative_luminance(hex: &str) -> Option<f64> {
    let (r, g, b) = parse_hex_color(hex)?;
    Some(0.2126 * srgb_to_linear(r) + 0.7152 * srgb_to_linear(g) + 0.0722 * srgb_to_linear(b))
}

fn wcag_contrast_ratio(fg: &str, bg: &str) -> Option<f64> {
    let l1 = relative_luminance(fg)?;
    let l2 = relative_luminance(bg)?;
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    Some((hi + 0.05) / (lo + 0.05))
}

#[test]
fn palette_foregrounds_meet_wcag_aa_contrast() {
    for (name, scheme) in [("LIGHT", ColorScheme::LIGHT), ("DARK", ColorScheme::DARK)] {
        for (bg_name, bg) in [
            ("bg", scheme.bg),
            ("surface", scheme.surface),
            ("surface2", scheme.surface2),
        ] {
            for (fg_name, fg) in [
                ("text", scheme.text),
                ("text2", scheme.text2),
                ("text3", scheme.text3),
                ("accent", scheme.accent),
                ("green", scheme.green),
                ("red", scheme.red),
                ("blue", scheme.blue),
                ("yellow", scheme.yellow),
            ] {
                let ratio = wcag_contrast_ratio(fg, bg);
                assert!(
                    ratio.is_some_and(|r| r >= 4.5),
                    "{name}.{fg_name} ({fg}) on {bg_name} ({bg}) failed 6-hex / WCAG AA contrast: {ratio:?}"
                );
            }
        }
    }
}
