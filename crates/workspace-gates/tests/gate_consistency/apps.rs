// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

use super::*;

/// The `id` every app's `<main>` must carry: the `href` of `ui::skip_link`.
/// Repeated from `crates/ui/src/a11y.rs` because this test reads app source as
/// text.
const MAIN_LANDMARK_ID: &str = "id: \"main-content\"";

fn app_dirs_with(marker: &str) -> Result<Vec<String>> {
    let mut apps: Vec<String> = std::fs::read_dir(repo_root().join("apps"))?
        .filter_map(std::result::Result::ok)
        .filter(|e| e.path().join(marker).is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    apps.sort();
    assert!(!apps.is_empty(), "found no apps with `{marker}` to check");
    Ok(apps)
}

/// Every app renders the skip link, a `main` element with the `id` the link
/// points at, and a `DocumentHead`, which injects the focus rule that reveals
/// the link.
#[test]
fn every_app_pairs_its_skip_link_with_a_main_landmark() -> Result<()> {
    let root = repo_root();
    let apps = app_dirs_with("Cargo.toml")?;

    let mut broken: Vec<String> = Vec::new();

    for app in &apps {
        let src_dir = root.join("apps").join(app).join("src");
        let mut rs_files = BTreeMap::new();
        collect_dir(&root, &src_dir, true, &["rs"], &mut rs_files)?;
        let mut body = String::new();
        for path in rs_files.into_values() {
            body.push_str(&std::fs::read_to_string(&path)?);
            body.push('\n');
        }

        let mut fail = |reason: &str| broken.push(format!("{app}: {reason}"));

        if !body.contains("skip_link {") {
            fail("renders no skip link");
        }
        if body.matches("skip_link {").count() > 1 {
            fail("renders more than one skip link");
        }
        if !body.contains(MAIN_LANDMARK_ID) {
            fail("nothing carries id=\"main-content\" for the link to point at");
        }
        if !body.contains("DocumentHead") {
            fail("renders no DocumentHead, so nothing injects the focus rule");
        }
        if !body.contains("EdamAnnotations")
            || !body.contains("topic_")
            || !body.contains("operation_")
        {
            fail(
                "declares no EDAM ontology annotations (EdamAnnotations with topic_ and operation_)",
            );
        }

        // The link's href is fixed in `ui::skip_link`. An app that spells out a
        // target is not using that component, and so is not covered by the
        // focus rule or by the id checked above.
        if body
            .lines()
            .any(|l| l.contains("skip_link {") && l.contains("target:"))
        {
            fail("passes a target to skip_link, but ui::skip_link takes no props");
        }
        if body.contains("simpleanalyticscdn.com") || body.contains("latest.js") {
            fail("still references Simple Analytics JS instead of the no-JS pixel");
        }
        if !body.contains("SimpleAnalyticsBadge {") || !body.contains("path:") {
            fail("must pass per-app path to SimpleAnalyticsBadge for no-JS analytics");
        }
    }

    assert!(
        broken.is_empty(),
        "skip-link wiring is wrong:\n  {}",
        broken.join("\n  ")
    );
    Ok(())
}

/// `smarts-evoliposuction` is excluded from the workspace, commits its
/// `Cargo.lock`, declares its own `[workspace]` (Cargo refuses to build it
/// otherwise) and inherits nothing from the root manifest.
#[test]
fn the_excluded_tool_declares_itself_a_standalone_workspace() -> Result<()> {
    const TOOL: &str = "apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction";

    let root_manifest = read("Cargo.toml")?;
    assert!(
        root_manifest.contains(&format!("exclude = [\"{TOOL}\"]")),
        "{TOOL} is not in the root `exclude`. Either it was added to `members`, \
         which changes the shipped dependency graph, or it is neither a member \
         nor excluded -- in which case Cargo refuses to build it."
    );
    assert!(
        !root_manifest.contains(&format!("\"{TOOL}\",")),
        "{TOOL} is back in `members`"
    );

    let tool_manifest = read(&format!("{TOOL}/Cargo.toml"))?;
    assert!(
        repo_root().join(format!("{TOOL}/Cargo.lock")).exists(),
        "{TOOL}/Cargo.lock is missing; standalone excluded crates must commit their lockfile for `--locked` builds"
    );

    // Comments are stripped before anything is searched. The manifest explains at
    // length why it neither inherits nor joins the workspace, and that prose
    // quotes `[workspace]` and `workspace = true` verbatim -- so a search over the
    // raw text finds this test's own subject matter in a comment and passes a
    // manifest that has the very problem being looked for. Not hypothetical:
    // deleting the `[workspace]` table left the test green until this.
    let code: String = tool_manifest
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");

    assert!(
        code.contains("[workspace]"),
        "{TOOL}/Cargo.toml has no `[workspace]` table, so Cargo walks up to the \
         root, finds it is not a member, and refuses to build it"
    );

    for inherit in [
        ".workspace = true",  // [package] and [lints] inheritance
        "{ workspace = true", // dependency inheritance
        "{ workspace = true,",
    ] {
        assert!(
            !code.contains(inherit),
            "{TOOL}/Cargo.toml contains `{inherit}` outside a comment, so it \
             still inherits from the workspace, which requires being a member. \
             Either the values are spelled out or it is back in `members`."
        );
    }

    Ok(())
}

/// No source file in the workspace is longer than this, unless it is listed in
/// [`OVERSIZED`] with a reason.
const MAX_FILE_LINES: usize = 800;

/// Files allowed past [`MAX_FILE_LINES`], each with why.
const OVERSIZED: &[(&str, &str)] = &[];

#[test]
fn no_source_file_is_longer_than_the_limit() -> Result<()> {
    let root = repo_root();
    let mut rs_files = BTreeMap::new();
    collect_dir(&root, &root, true, &["rs"], &mut rs_files)?;

    let mut over: Vec<(usize, String)> = Vec::new();
    for (rel, path) in rs_files {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let lines = text.lines().count();
        if lines > MAX_FILE_LINES && !OVERSIZED.iter().any(|(p, _)| *p == rel) {
            over.push((lines, rel));
        }
    }

    over.sort_unstable();
    assert!(
        over.is_empty(),
        "{} file(s) over {MAX_FILE_LINES} lines:\n  {}\n\
         Split it, or add it to OVERSIZED in apps.rs with a reason.",
        over.len(),
        over.iter()
            .rev()
            .map(|(n, p)| format!("{n:>5}  {p}"))
            .collect::<Vec<_>>()
            .join("\n  "),
    );
    Ok(())
}

/// Every [`OVERSIZED`] entry names a file that exists and is still over the
/// limit.
#[test]
fn the_oversized_list_has_no_stale_entries() -> Result<()> {
    for (path, _) in OVERSIZED {
        let full = repo_root().join(path);
        assert!(
            full.exists(),
            "{path} is on the OVERSIZED list but is not in the tree; \
             drop the entry"
        );
        let lines = std::fs::read_to_string(&full)?.lines().count();
        assert!(
            lines > MAX_FILE_LINES,
            "{path} is on the OVERSIZED list ({lines} lines <= {MAX_FILE_LINES}); \
             drop the entry"
        );
    }
    Ok(())
}

fn extract_quoted_values(raw: &str) -> Vec<&str> {
    let mut values = Vec::new();
    let mut rest = raw;
    while let Some((_, after_open)) = rest.split_once('"') {
        let Some((val, after_close)) = after_open.split_once('"') else {
            break;
        };
        values.push(val);
        rest = after_close;
    }
    values
}

#[test]
fn every_app_dioxus_toml_references_existing_paths() -> Result<()> {
    let root = repo_root();
    let apps = app_dirs_with("Dioxus.toml")?;

    let mut problems = Vec::new();
    for app in apps {
        let app_dir = root.join("apps").join(&app);
        let toml = std::fs::read_to_string(app_dir.join("Dioxus.toml"))?;
        for (idx, raw) in toml.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("asset_dir")
                && let Some(val) = extract_quoted_values(rest).first().copied()
                && !app_dir.join(val).exists()
            {
                problems.push(format!(
                    "apps/{app}/Dioxus.toml:{}: missing asset_dir `{val}`",
                    idx + 1
                ));
            }
            if let Some(rest) = line.strip_prefix("watch_path") {
                for val in extract_quoted_values(rest) {
                    if !app_dir.join(val).exists() {
                        problems.push(format!(
                            "apps/{app}/Dioxus.toml:{}: missing watch_path `{val}`",
                            idx + 1
                        ));
                    }
                }
            }
            if let Some(rest) = line.strip_prefix("title")
                && rest.trim_start().starts_with('=')
                && let Some(val) = extract_quoted_values(rest).first().copied()
                && !val.is_ascii()
            {
                problems.push(format!(
                    "apps/{app}/Dioxus.toml:{}: non-ASCII title `{val}`",
                    idx + 1
                ));
            }
        }
    }

    assert!(
        problems.is_empty(),
        "Dioxus.toml path/title check failed:\n  {}",
        problems.join("\n  ")
    );
    Ok(())
}
