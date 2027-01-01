// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Programmatic document head management.

#![expect(
    clippy::empty_enums,
    reason = "Dioxus Props derive macro generates an empty helper enum"
)]

use crate::a11y::SKIP_LINK_FOCUS_CSS;
use crate::components::simple_analytics_badge::ANALYTICS_PIXEL_CSS;
use crate::fonts::font_face_css;
use crate::theme::{ColorScheme, Typography};
use crate::webmcp::{WebMcpConfig, bioschemas_json_ld, capabilities_script, json_string};
use dioxus::document::{Document, document};
use dioxus::prelude::*;

/// CSS class for fixed-size containers that uniformly scale an inline `<svg>` to fit within both width and height.
pub const SVG_CONTAIN_CLASS: &str = "ui-svg-contain";

/// CSS class for fluid-height cards that cap an inline `<svg>` to the container width and a bounded height.
pub const SVG_FLUID_CLASS: &str = "ui-svg-fluid";

/// Page reset and control states. `:where()` keeps specificity at zero so
/// component and app styles win. Ligatures are off because they would merge
/// characters of a SMILES string.
const BASE_CSS: &str = "\
*, *::before, *::after { box-sizing: border-box; }
:where(body) { margin: 0; font-variant-ligatures: none; }
:where(h1, h2, h3, h4, strong) { font-weight: 600; }
:where(h1, h2, h3, h4) { line-height: 1.3; }
:where(button, input, select, textarea) { font: inherit; color: inherit; }
:where(code, textarea) { font-family: 'JetBrains Mono', ui-monospace, monospace; }
:where(a, button, input, select, textarea, summary):focus-visible { outline: 2px solid #0b5cab; outline-offset: 2px; }
button:not(:disabled):hover { filter: brightness(0.95); }";

/// Font stack and text color inherited by everything an app leaves unstyled.
fn body_css() -> String {
    let light = ColorScheme::LIGHT;
    format!(
        ":where(body) {{ background: {}; color: {}; font-family: {}; font-size: {}; line-height: {}; }}",
        light.bg,
        light.text,
        Typography::SANS,
        Typography::BODY,
        Typography::LINE_HEIGHT
    )
}

const SVG_FIT_CSS: &str = ".ui-svg-contain { width: 100%; height: 100%; min-width: 0; min-height: 0; display: flex; align-items: center; justify-content: center; overflow: hidden; }\n.ui-svg-contain > svg { display: block; width: 100%; height: 100%; max-width: 100%; max-height: 100%; }\n.ui-svg-fluid { width: 100%; min-width: 0; overflow: hidden; }\n.ui-svg-fluid > svg { display: block; margin-inline: auto; max-width: 100%; max-height: 260px; height: auto; }";

fn sync_document_lang(doc: &dyn Document, lang: &str) {
    if !lang.is_empty() {
        let escaped = json_string(lang);
        doc.eval(format!("document.documentElement.lang = {escaped};"));
    }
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
/// and optional `WebMCP` / JSON-LD descriptors once on component mount (`use_hook`).
/// Subsequent prop updates after mount are ignored.
#[component]
pub fn DocumentHead(props: DocumentHeadProps) -> Element {
    use_hook(move || {
        let doc = document();
        apply_document_head(&*doc, props);
    });

    VNode::empty()
}

fn apply_document_head(doc: &dyn Document, props: DocumentHeadProps) {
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

    doc.set_title(title.clone());
    sync_document_lang(doc, &lang);
    inject_meta_tags(
        doc,
        MetaTags {
            title,
            description,
            og_type,
            og_url,
            og_site_name,
            canonical,
        },
    );
    inject_theme_meta(doc, theme_colors);
    inject_scripts(doc, scripts, inline_script);
    inject_structured_data(doc, webmcp);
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
        Some(format!(
            "{}\n{BASE_CSS}\n{}\n{SKIP_LINK_FOCUS_CSS}\n{ANALYTICS_PIXEL_CSS}\n{SVG_FIT_CSS}",
            font_face_css(),
            body_css()
        )),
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
        doc.create_head_element("script", &[], Some(format!("(function(){{\n{js}\n}})();")));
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
    use std::cell::RefCell;

    struct RecordedHeadElement {
        tag: String,
        attrs: Vec<(String, String)>,
        contents: Option<String>,
    }

    #[derive(Default)]
    struct RecordingDocument {
        titles: RefCell<Vec<String>>,
        evals: RefCell<Vec<String>>,
        head_elements: RefCell<Vec<RecordedHeadElement>>,
    }

    impl Document for RecordingDocument {
        fn eval(&self, js: String) -> dioxus::document::Eval {
            self.evals.borrow_mut().push(js);
            dioxus::document::NoOpDocument.eval(String::new())
        }

        fn set_title(&self, title: String) {
            self.titles.borrow_mut().push(title);
        }

        fn create_head_element(
            &self,
            name: &str,
            attributes: &[(&str, String)],
            contents: Option<String>,
        ) {
            self.head_elements.borrow_mut().push(RecordedHeadElement {
                tag: name.to_string(),
                attrs: attributes
                    .iter()
                    .map(|(k, v)| ((*k).to_string(), v.clone()))
                    .collect(),
                contents,
            });
        }
    }

    fn full_head_props() -> DocumentHeadProps {
        DocumentHeadProps {
            title: "Unit App".to_string(),
            lang: "en".to_string(),
            description: Some("Screen SMILES".to_string()),
            og_type: Some("website".to_string()),
            og_url: Some("https://example.org/app".to_string()),
            og_site_name: Some("Suite".to_string()),
            canonical: Some("https://example.org/app".to_string()),
            theme_colors: Some(("#ffffff", "#000000")),
            scripts: vec![ExternalScript::new("https://example.org/lib.js")],
            inline_script: Some("const x = 1; // trailing comment".to_string()),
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

    fn render_full_head() -> Element {
        let props = full_head_props();
        rsx! {
            DocumentHead {
                title: props.title,
                lang: props.lang,
                description: props.description,
                og_type: props.og_type,
                og_url: props.og_url,
                og_site_name: props.og_site_name,
                canonical: props.canonical,
                theme_colors: props.theme_colors,
                scripts: props.scripts,
                inline_script: props.inline_script,
                webmcp: props.webmcp,
            }
        }
    }

    #[test]
    fn document_head_builds_empty_body_and_injects_all_head_elements() {
        let mut dom = VirtualDom::new(render_full_head);
        let edits = format!("{:?}", dom.rebuild_to_vec());
        assert!(
            edits.contains("CreatePlaceholder"),
            "DocumentHead must render an empty body placeholder: {edits}"
        );

        let doc = RecordingDocument::default();
        apply_document_head(&doc, full_head_props());
        assert_eq!(doc.titles.borrow().as_slice(), ["Unit App"]);
        assert_eq!(
            doc.evals.borrow().as_slice(),
            [r#"document.documentElement.lang = "en";"#]
        );

        let elements = doc.head_elements.borrow();
        let has_meta = |attr: &str, key: &str, content: &str| {
            elements.iter().any(|el| {
                el.tag == "meta"
                    && el.attrs.iter().any(|(k, v)| k == attr && v == key)
                    && el.attrs.iter().any(|(k, v)| k == "content" && v == content)
            })
        };
        assert!(has_meta("name", "description", "Screen SMILES"));
        assert!(has_meta("property", "og:title", "Unit App"));
        assert!(has_meta("name", "color-scheme", "light dark"));
        assert!(elements.iter().any(|el| {
            el.tag == "link" && el.attrs.iter().any(|(k, v)| k == "rel" && v == "canonical")
        }));
        assert!(elements.iter().any(|el| {
            el.tag == "script"
                && el.contents.as_deref().is_some_and(|js| {
                    js.starts_with("(function(){\n") && js.ends_with("// trailing comment\n})();")
                })
        }));
        assert!(elements.iter().any(|el| {
            el.tag == "script"
                && el
                    .attrs
                    .iter()
                    .any(|(k, v)| k == "type" && v == "application/ld+json")
                && el
                    .contents
                    .as_deref()
                    .is_some_and(|s| s.contains("unit_app"))
        }));
        assert!(
            elements.iter().any(|el| {
                el.tag == "style"
                    && el.contents.as_deref().is_some_and(|css| {
                        css.contains(&format!(".{SVG_CONTAIN_CLASS}"))
                            && css.contains(&format!(".{SVG_FLUID_CLASS}"))
                            && css.contains("max-width: 100%")
                            && css.contains("max-height: 260px")
                    })
            }),
            "injected <style> must include SVG fitting rules"
        );
    }

    #[test]
    fn unstyled_text_inherits_the_sans_stack() {
        assert!(
            body_css().contains(Typography::SANS),
            "body rule must set the sans stack: {}",
            body_css()
        );
    }

    #[test]
    fn blank_lang_skips_lang_eval_and_single_theme_sets_light_only_scheme() {
        let doc = RecordingDocument::default();
        let mut props = full_head_props();
        props.lang = "   ".to_string();
        props.theme_colors = Some(("#ffffff", "#ffffff"));
        apply_document_head(&doc, props);

        assert!(
            doc.evals.borrow().is_empty(),
            "blank lang should not overwrite documentElement.lang"
        );
        assert!(doc.head_elements.borrow().iter().any(|el| {
            el.tag == "meta"
                && el
                    .attrs
                    .iter()
                    .any(|(k, v)| k == "name" && v == "color-scheme")
                && el.attrs.iter().any(|(k, v)| k == "content" && v == "light")
        }));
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
