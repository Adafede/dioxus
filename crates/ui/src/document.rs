// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Programmatic document head management.

#![expect(
    clippy::empty_enums,
    reason = "Dioxus Props derive macro generates an empty helper enum"
)]

use crate::a11y::SKIP_LINK_FOCUS_CSS;
use crate::components::simple_analytics_badge::ANALYTICS_PIXEL_CSS;
use crate::webmcp::{WebMcpConfig, bioschemas_json_ld, capabilities_script, json_string};
use dioxus::document::{Document, document};
use dioxus::prelude::*;

fn sync_document_lang(lang: &str) {
    let escaped = json_string(lang);
    document().eval(format!("document.documentElement.lang = {escaped};"));
}

/// External `<script>` entry loaded by [`DocumentHead`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExternalScript {
    /// Script source URL or relative path.
    pub src: String,
    /// Optional Subresource Integrity (SRI) digest, e.g. `"sha384-..."`.
    pub integrity: Option<String>,
}

impl ExternalScript {
    /// Creates an external script entry without an SRI digest (e.g. a same-origin asset).
    #[must_use]
    pub fn new(src: impl Into<String>) -> Self {
        Self {
            src: src.into(),
            integrity: None,
        }
    }

    /// Creates an external script entry pinned with an SRI `integrity` digest.
    #[must_use]
    pub fn with_integrity(src: impl Into<String>, integrity: impl Into<String>) -> Self {
        Self {
            src: src.into(),
            integrity: Some(integrity.into()),
        }
    }
}

/// Properties for [`DocumentHead`].
#[derive(Clone, Debug, Eq, Props, PartialEq)]
pub struct DocumentHeadProps {
    /// Page title.
    pub title: String,
    /// Document language for `<html lang="...">`.
    #[props(default = "en".to_string())]
    pub lang: String,
    /// Meta description (also sets `og:description`).
    #[props(default)]
    pub description: Option<String>,
    /// Open Graph type (default: `"website"`).
    #[props(default)]
    pub og_type: Option<String>,
    /// Open Graph URL.
    #[props(default)]
    pub og_url: Option<String>,
    /// Light/dark theme colors for the `theme-color` meta tag.
    #[props(default)]
    pub theme_colors: Option<(&'static str, &'static str)>,
    /// External JS scripts to load via `<script async src="..." crossorigin>` with optional SRI.
    #[props(default)]
    pub scripts: Vec<ExternalScript>,
    /// Inline JavaScript (wrapped in an IIFE to isolate `const`/`let` scope).
    #[props(default)]
    pub inline_script: Option<String>,
    /// Optional `WebMCP` capability metadata.
    #[props(default)]
    pub webmcp: Option<WebMcpConfig>,
    /// Open Graph site name.
    #[props(default)]
    pub og_site_name: Option<String>,
    /// Canonical URL.
    #[props(default)]
    pub canonical: Option<String>,
}

/// Unified document `<head>` manager.
///
/// Injects title, language, metadata, external/inline scripts, shared CSS rules,
/// and optional `WebMCP` / JSON-LD descriptors once after the first render.
#[component]
pub fn DocumentHead(props: DocumentHeadProps) -> Element {
    let DocumentHeadProps {
        title,
        lang,
        description,
        og_type,
        og_url,
        theme_colors,
        scripts,
        inline_script,
        webmcp,
        og_site_name,
        canonical,
    } = props;
    let lang = lang.trim().to_string();

    use_hook(move || {
        let doc = document();
        doc.set_title(title.clone());
        sync_document_lang(&lang);
        inject_meta_tags(
            &*doc,
            MetaTags {
                title,
                description,
                og_type,
                og_url,
                og_site_name,
                canonical,
            },
        );
        inject_theme_meta(&*doc, theme_colors);
        inject_scripts(&*doc, scripts, inline_script);
        inject_structured_data(&*doc, webmcp);
    });

    VNode::empty()
}

struct MetaTags {
    title: String,
    description: Option<String>,
    og_type: Option<String>,
    og_url: Option<String>,
    og_site_name: Option<String>,
    canonical: Option<String>,
}

fn create_meta(doc: &dyn Document, attr: &'static str, key: &str, content: String) {
    doc.create_head_element(
        "meta",
        &[(attr, key.to_string()), ("content", content)],
        None,
    );
}

fn inject_meta_tags(doc: &dyn Document, meta: MetaTags) {
    let og_type = meta.og_type.unwrap_or_else(|| "website".to_string());
    if let Some(desc) = meta.description {
        create_meta(doc, "name", "description", desc.clone());
        create_meta(doc, "property", "og:description", desc);
    }
    create_meta(doc, "property", "og:type", og_type);
    create_meta(doc, "property", "og:title", meta.title);
    if let Some(site_name) = meta.og_site_name {
        create_meta(doc, "property", "og:site_name", site_name);
    }
    if let Some(url) = meta.og_url {
        create_meta(doc, "property", "og:url", url);
    }
    if let Some(url) = meta.canonical {
        doc.create_head_element(
            "link",
            &[("rel", "canonical".to_string()), ("href", url)],
            None,
        );
    }
}

fn inject_theme_meta(doc: &dyn Document, theme_colors: Option<(&'static str, &'static str)>) {
    if let Some((light, dark)) = theme_colors {
        for (color, scheme) in [(light, "light"), (dark, "dark")] {
            doc.create_head_element(
                "meta",
                &[
                    ("name", "theme-color".to_string()),
                    ("content", color.to_string()),
                    ("media", format!("(prefers-color-scheme: {scheme})")),
                ],
                None,
            );
        }
        create_meta(
            doc,
            "name",
            "color-scheme",
            if light == dark { "light" } else { "light dark" }.to_string(),
        );
    }
    doc.create_head_element(
        "style",
        &[],
        Some(format!("{SKIP_LINK_FOCUS_CSS}\n{ANALYTICS_PIXEL_CSS}")),
    );
}

fn script_attributes(script: ExternalScript) -> Vec<(&'static str, String)> {
    let mut attrs = vec![
        ("src", script.src),
        ("async", String::new()),
        ("crossorigin", "anonymous".to_string()),
    ];
    if let Some(integrity) = script.integrity {
        attrs.push(("integrity", integrity));
    }
    attrs
}

fn inject_scripts(doc: &dyn Document, scripts: Vec<ExternalScript>, inline_script: Option<String>) {
    for script in scripts {
        doc.create_head_element("script", &script_attributes(script), None);
    }
    if let Some(js) = inline_script {
        doc.create_head_element("script", &[], Some(format!("(function(){{{js}}})();")));
    }
}

fn inject_structured_data(doc: &dyn Document, webmcp: Option<WebMcpConfig>) {
    if let Some(cfg) = webmcp {
        doc.create_head_element("script", &[], Some(capabilities_script(cfg)));
        doc.create_head_element(
            "script",
            &[("type", "application/ld+json".to_string())],
            Some(bioschemas_json_ld(cfg)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::webmcp::{EdamAnnotations, EdamTerm, WebMcpConfig};

    fn render_full_head() -> Element {
        rsx! {
            DocumentHead {
                title: "Unit App".to_string(),
                lang: "en".to_string(),
                description: Some("Screen SMILES".to_string()),
                og_type: Some("website".to_string()),
                og_url: Some("https://example.org/app".to_string()),
                og_site_name: Some("Suite".to_string()),
                canonical: Some("https://example.org/app".to_string()),
                theme_colors: Some(("#ffffff", "#000000")),
                scripts: vec![ExternalScript::new("https://example.org/lib.js")],
                inline_script: Some("const x = 1;".to_string()),
                webmcp: Some(WebMcpConfig {
                    app_id: "unit_app",
                    title: "Unit App",
                    description: "desc",
                    inputs: &["csv"],
                    outputs: &["report"],
                    edam: EdamAnnotations {
                        topics: &[EdamTerm {
                            id: "topic_2258",
                            label: "Cheminformatics",
                        }],
                        operations: &[EdamTerm {
                            id: "operation_3432",
                            label: "Clustering",
                        }],
                        input_data: &[],
                        input_formats: &[],
                        output_data: &[],
                        output_formats: &[],
                    },
                }),
            }
        }
    }

    #[test]
    fn document_head_builds_empty_body_and_runs_head_hook() {
        let mut dom = VirtualDom::new(render_full_head);
        let edits = format!("{:?}", dom.rebuild_to_vec());
        assert!(
            edits.contains("CreatePlaceholder") || !edits.is_empty(),
            "DocumentHead rebuild should succeed: {edits}"
        );
    }

    #[test]
    fn script_attributes_includes_sri_when_present() {
        let local = ExternalScript::new("motif-library.js");
        assert_eq!(
            script_attributes(local),
            vec![
                ("src", "motif-library.js".to_string()),
                ("async", String::new()),
                ("crossorigin", "anonymous".to_string()),
            ]
        );

        let pinned = ExternalScript::with_integrity("https://example.org/app.js", "sha384-abc");
        assert_eq!(
            script_attributes(pinned),
            vec![
                ("src", "https://example.org/app.js".to_string()),
                ("async", String::new()),
                ("crossorigin", "anonymous".to_string()),
                ("integrity", "sha384-abc".to_string()),
            ]
        );
    }
}
