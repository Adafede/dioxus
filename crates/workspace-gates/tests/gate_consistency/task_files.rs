// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

use super::*;

/// `make/all.toml` names every file in `make/`; one it does not name is never
/// loaded, and its tasks are missing without an error.
#[test]
fn every_task_file_is_extended() -> Result<()> {
    let root = repo_root();
    let on_disk: Vec<String> = make_toml_paths(&root)?
        .into_iter()
        .filter(|p| p.file_name().is_some_and(|n| n != "all.toml"))
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();

    let all = read("make/all.toml")?;
    let named: BTreeSet<&str> = all
        .lines()
        .filter_map(|line| line.trim().strip_prefix("{ path = "))
        .filter_map(|rest| rest.split('"').nth(1))
        .collect();

    let missing: Vec<&String> = on_disk
        .iter()
        .filter(|f| !named.contains(f.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "these files are in `make/` but not in `make/all.toml`, so cargo-make \
         never loads them and their tasks do not exist: {missing:?}"
    );
    assert!(
        !named.is_empty(),
        "`make/all.toml` names no task files, so the gate has no tasks"
    );
    Ok(())
}
