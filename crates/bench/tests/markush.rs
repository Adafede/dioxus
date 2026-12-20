// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! The markush goldens are current and the `RDKit` reading meets its floors.

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(bench::workspace_root().join(path)).map_err(|e| e.to_string())
}

#[test]
fn emitted_cx_smiles_and_page_are_current() -> Result<(), String> {
    let root = bench::workspace_root();
    let series = bench::markush::load_series(&root).map_err(|e| e.to_string())?;
    let emitted = bench::markush::emit(&series);
    assert_eq!(
        read("crates/bench/golden/markush_emitted.tsv")?,
        emitted,
        "cxsmiles-core output changed; run `bench markush`, `python -I oracle/markush.py .`, \
         then `bench markush` again"
    );
    let judged = bench::markush::load_judged(&root).map_err(|e| e.to_string())?;
    assert_eq!(
        judged.len(),
        series.len(),
        "RDKit reading covers another panel"
    );
    assert_eq!(
        read("docs/benchmarks/markush.md")?,
        bench::markush::render_markdown(&judged, &emitted),
        "docs/benchmarks/markush.md is stale; rerun `bench markush`"
    );
    Ok(())
}

#[test]
fn rdkit_reading_meets_the_cxsmiles_floors() -> Result<(), String> {
    let root = bench::workspace_root();
    let judged = bench::markush::load_judged(&root).map_err(|e| e.to_string())?;
    let scores = bench::markush::score(&judged);
    let floors = bench::Floors::parse(&read("mk.local")?);
    for (name, rate) in [
        ("CXSMILES_PARSE", scores.parse),
        ("CXSMILES_RECALL", scores.recall),
        ("CXSMILES_PRECISION", scores.precision),
    ] {
        let floor = floors
            .get(name)
            .ok_or_else(|| format!("mk.local lacks SCIENCE_FLOOR_{name}_PERMILLE"))?;
        let measured = rate.permille();
        println!("{name}: {measured}‰ (floor {floor}‰)");
        assert!(
            measured >= floor,
            "{name} regressed: {measured}‰ < {floor}‰"
        );
    }
    Ok(())
}
