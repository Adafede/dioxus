// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

use super::*;

/// Reads tokens, not structure: the command is written once as a task script
/// and once as a folded YAML scalar with its arguments on later lines.
fn mutated_packages(text: &str) -> BTreeSet<&str> {
    let mut names = BTreeSet::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        while let Some(word) = words.next() {
            if word == "--package"
                && let Some(name) = words.next()
            {
                names.insert(name);
            }
        }
    }
    names
}

/// `cargo-mutants` reads only `.cargo/mutants.toml` unless given `--config`, so
/// a `mutants.toml` at the repository root would be read by nothing.
#[test]
fn the_mutants_config_is_where_cargo_mutants_looks_for_it() {
    assert!(
        repo_root().join(".cargo/mutants.toml").exists(),
        "`.cargo/mutants.toml` is missing. `cargo mutants` reads that path and \
         no other without `--config`, and no task or CI job passes one."
    );
    assert!(
        !repo_root().join("mutants.toml").exists(),
        "there is a `mutants.toml` at the repository root, which `cargo mutants` \
         never reads. Move it to `.cargo/mutants.toml` or pass `--config` \
         everywhere; two configs is worse than none."
    );
}

/// `MUTANTS_PACKAGES` in `mk.local` and the `mutants-list` task name the same
/// packages.
#[test]
fn the_mutants_task_names_a_scope() -> Result<()> {
    let mk_local = read("mk.local")?;
    let scope: BTreeSet<&str> = mk_local
        .lines()
        .find_map(|line| line.trim().strip_prefix("MUTANTS_PACKAGES=("))
        .and_then(|rest| rest.split(')').next())
        .map_or_default(|names| names.split_whitespace().collect());
    assert!(
        !scope.is_empty(),
        "no `MUTANTS_PACKAGES` in `mk.local`, so `./mk mutants` mutates the whole \
         workspace, rendering crates included"
    );
    assert!(
        read("mk")?.contains("    mutants)"),
        "`./mk` has no `mutants` gate to run the scope in `mk.local`"
    );
    let listed: String = makefiles()?
        .lines()
        .filter(|line| line.contains("cargo mutants") && line.contains("--list"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(
        mutated_packages(&listed),
        scope,
        "`mutants-list` lists a different scope from `MUTANTS_PACKAGES` in `mk.local`"
    );
    Ok(())
}
