// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Bundled Latin subsets of the two typefaces, so no app requests a font host.

#![expect(
    clippy::volatile_composites,
    reason = "the asset! expansion reads a slice through a volatile pointer"
)]

use dioxus::prelude::*;

const INTER: Asset = asset!("/assets/fonts/inter-latin.woff2");
const JETBRAINS_MONO: Asset = asset!("/assets/fonts/jetbrains-mono-latin.woff2");

/// `@font-face` rules for the families that lead the `Typography` stacks.
pub(crate) fn font_face_css() -> String {
    [("Inter", INTER), ("JetBrains Mono", JETBRAINS_MONO)]
        .map(|(family, font)| {
            format!(
                "@font-face {{ font-family: '{family}'; font-style: normal; font-weight: 100 900; font-display: swap; src: url('{font}') format('woff2'); }}"
            )
        })
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::font_face_css;
    use crate::theme::Typography;

    #[test]
    fn font_faces_match_the_families_leading_the_type_stacks() {
        let css = font_face_css();
        for (family, file, stack) in [
            ("'Inter'", "inter-latin", Typography::SANS),
            ("'JetBrains Mono'", "jetbrains-mono-latin", Typography::MONO),
        ] {
            assert!(
                css.contains(&format!("font-family: {family}")) && css.contains(file),
                "missing @font-face for {family}: {css}"
            );
            assert!(
                stack.starts_with(family),
                "type stack must lead with the bundled {family}: {stack}"
            );
        }
    }
}
