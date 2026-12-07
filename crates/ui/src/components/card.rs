// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Card component for displaying grouped content.

#![expect(
    clippy::empty_enums,
    reason = "Dioxus Props derive macro generates an empty helper enum"
)]

use crate::theme::{Interaction, Radius, Spacing, StyleBuilder, Theme, Typography};
use crate::url::is_safe_href;
use dioxus::prelude::*;

/// Properties for the [`Card`] component.
#[derive(Clone, Props, Debug, PartialEq)]
pub struct CardProps {
    /// Card title.
    pub title: String,
    /// Card content (description or body).
    #[props(default)]
    pub children: Option<Element>,
    /// Optional href making the card heading a link (`http:`, `https:`, `mailto:`, `#fragment`, or relative path).
    #[props(default)]
    pub href: Option<String>,
    /// Semantic heading level (`1..=6`, clamped; defaults to `2`).
    #[props(default = 2)]
    pub heading_level: u8,
    /// Light/dark theme.
    #[props(default)]
    pub theme: Theme,
}

/// Card component for displaying grouped content in a semantic `<article>`.
///
/// # Example
///
/// ```rust
/// use dioxus::prelude::*;
/// use ui::{Card, Theme};
///
/// fn app() -> Element {
///     rsx! {
///         Card {
///             title: "My App".to_string(),
///             href: Some("https://example.com".to_string()),
///             theme: Theme::Light,
///             "Description of the app"
///         }
///     }
/// }
///
/// let mut dom = VirtualDom::new(app);
/// dom.rebuild_in_place();
/// ```
#[component]
pub fn Card(props: CardProps) -> Element {
    let colors = props.theme.colors();

    let card_style = StyleBuilder::with_capacity(240)
        .background_color(colors.surface)
        .property_fmt("border", format_args!("1px solid {}", colors.border))
        .border_radius(Radius::MD)
        .padding(Spacing::LG)
        .box_shadow(props.theme.card_shadow())
        .transition(Interaction::TRANSITION_DEFAULT)
        .display("flex")
        .flex_direction("column")
        .gap(Spacing::MD)
        .build();

    let title_style = StyleBuilder::with_capacity(160)
        .font_size(Typography::H2)
        .font_family(Typography::SANS)
        .font_weight("600")
        .color(colors.text)
        .margin("0")
        .line_height(Typography::LINE_HEIGHT)
        .build();

    let content_style = StyleBuilder::body_text_style(colors.text2)
        .property("min-width", "0")
        .build();
    let safe_href = props.href.filter(|h| is_safe_href(h));
    let heading = render_card_heading(props.heading_level, title_style, &props.title, safe_href);

    rsx! {
        article {
            style: card_style,
            {heading}
            if let Some(children) = props.children {
                div { style: content_style, {children} }
            }
        }
    }
}

fn render_card_heading(
    level: u8,
    title_style: String,
    title: &str,
    href: Option<String>,
) -> Element {
    let inner = href.map_or_else(
        || rsx! { "{title}" },
        |href| {
            let link_style = StyleBuilder::with_capacity(64)
                .text_decoration("underline")
                .color("inherit")
                .cursor("pointer")
                .build();
            rsx! {
                a { href, style: link_style, "{title}" }
            }
        },
    );

    match level.clamp(1, 6) {
        1 => rsx! { h1 { style: title_style, {inner} } },
        3 => rsx! { h3 { style: title_style, {inner} } },
        4 => rsx! { h4 { style: title_style, {inner} } },
        5 => rsx! { h5 { style: title_style, {inner} } },
        6 => rsx! { h6 { style: title_style, {inner} } },
        _ => rsx! { h2 { style: title_style, {inner} } },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::render_debug;
    use crate::theme::ColorScheme;

    fn render_linked_light_card() -> Element {
        let description = "Interactive spectrum inspection";
        rsx! {
            Card {
                title: "MS/MS Viewer".to_string(),
                href: Some("https://example.org/msms".to_string()),
                theme: Theme::Light,
                "{description}"
            }
        }
    }

    fn render_plain_dark_card() -> Element {
        rsx! {
            Card {
                title: "Summary".to_string(),
                theme: Theme::Dark,
            }
        }
    }

    #[test]
    fn card_renders_linked_and_plain_variants() {
        let linked = render_debug(render_linked_light_card);
        assert!(
            linked.contains("MS/MS Viewer")
                && linked.contains("https://example.org/msms")
                && linked.contains("Interactive spectrum inspection")
                && linked.contains("text-decoration: underline"),
            "missing linked card contents in {linked}"
        );

        let plain = render_debug(render_plain_dark_card);
        assert!(
            plain.contains("Summary") && plain.contains(ColorScheme::DARK.surface),
            "missing dark plain card details in {plain}"
        );
        assert!(
            !plain.contains("cursor: pointer"),
            "non-linked card added link cursor"
        );
    }

    #[test]
    fn card_rejects_unsafe_href_schemes() {
        for bad in [
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            "   javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:msgbox(1)",
        ] {
            let mut dom = VirtualDom::new_with_props(
                Card,
                CardProps {
                    title: "Unsafe".to_string(),
                    children: None,
                    href: Some(bad.to_string()),
                    heading_level: 3,
                    theme: Theme::Light,
                },
            );
            let out = format!("{:?}", dom.rebuild_to_vec());
            assert!(
                !out.contains(bad) && !out.contains("cursor: pointer"),
                "unsafe href {bad:?} leaked into Card output: {out}"
            );
        }
    }
}
