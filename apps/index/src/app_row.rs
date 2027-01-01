// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the index project

//! One entry of the application list.

#![expect(
    clippy::empty_enums,
    reason = "Dioxus component macro generates a Props helper empty enum"
)]

use dioxus::prelude::*;
use ui::{ColorScheme, Spacing, StyleBuilder, Typography};

/// Catalog metadata rendered by [`AppRow`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AppInfo {
    /// Unique identifier, used as the Dioxus list key.
    pub(crate) id: &'static str,
    /// Application display title (e.g., "Lipid Selecto-rs").
    pub(crate) title: &'static str,
    /// Path under the deployed root (e.g., "./lipid-selecto-rs/").
    pub(crate) path: &'static str,
    /// What goes in and what comes out.
    pub(crate) io: &'static str,
    /// Short, clear description of functionality.
    pub(crate) description: &'static str,
}

/// `<article>` with the application link and its input and output beside the description.
#[component]
pub(crate) fn AppRow(app: AppInfo) -> Element {
    let light = ColorScheme::LIGHT;
    let row_style = StyleBuilder::new()
        .display("grid")
        .property(
            "grid-template-columns",
            "repeat(auto-fit, minmax(min(300px, 100%), 1fr))",
        )
        .property("gap", "8px 32px")
        .property("padding-block", Spacing::LG)
        .property_fmt("border-bottom", format_args!("1px solid {}", light.border))
        .build();
    let title_style = StyleBuilder::new()
        .font_size("1.125rem")
        .font_weight("600")
        .margin("0 0 4px")
        .line_height("1.3")
        .build();
    let link_style = StyleBuilder::new()
        .color(light.accent)
        .property("text-underline-offset", "3px")
        .build();
    let io_style = StyleBuilder::new()
        .font_family(Typography::MONO)
        .font_size(Typography::UI)
        .color(light.text3)
        .margin("0")
        .build();
    let description_style = StyleBuilder::new().color(light.text2).margin("0").build();

    rsx! {
        article { style: row_style,
            div {
                h3 { style: title_style,
                    a { href: app.path, style: link_style, "{app.title}" }
                }
                p { style: io_style, "{app.io}" }
            }
            p { style: description_style, "{app.description}" }
        }
    }
}
