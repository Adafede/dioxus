// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

use super::*;

/// Data that must never be committed, and why each file exists. Removing an
/// ignore rule therefore takes a change here as well.
const LOCAL_ONLY_DATA: &[(&str, &str)] = &[
    (
        "/apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/LMSD.sdf.zip",
        "downloaded from lipidmaps.org by `smarts-evoliposuction download`",
    ),
    (
        "/apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/LMSD.sdf.tsv",
        "the same records as the zip, converted to TSV",
    ),
    (
        "/apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/example_lipids.smi",
        "the scratch input used while developing a rule set",
    ),
    (
        "/smarts_results.csv",
        "the tool's default output name, so it lands in whatever directory it was run from",
    ),
    (
        "/example_lipids.smi",
        "a copy of the scratch input, left in the repository root",
    ),
    ("/smiles_sets/", "70 MB of SMILES split out of the TSV"),
    (
        "/smarts_results_tested_smarts/",
        "the tested SMARTS per class",
    ),
];

/// Each path is itself a `.gitignore` rule. Compared as text so the test also
/// runs in a checkout without `.git`.
#[test]
fn the_local_data_files_are_ignored() -> Result<()> {
    let gitignore = read(".gitignore")?;
    let mut missing = Vec::new();

    for (path, why) in LOCAL_ONLY_DATA {
        let rule = format!("\n{path}\n");
        if !gitignore.contains(&rule) {
            missing.push(format!("{path} ({why})"));
        }
    }

    assert!(
        missing.is_empty(),
        "these are outputs of `smarts-evoliposuction` and its input data, not \
         source, and `git add -A` would commit them: {missing:?}. Add each to \
         `.gitignore`, or delete it here and in LOCAL_ONLY_DATA on purpose."
    );
    assert!(
        !LOCAL_ONLY_DATA.is_empty(),
        "LOCAL_ONLY_DATA is empty, so this test proves nothing"
    );
    Ok(())
}
