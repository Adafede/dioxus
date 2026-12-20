// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Enforce the `SCIENCE_FLOOR_*` ratchets and keep the parity report current.

use std::sync::LazyLock;

type Measured = Result<(bench::ParityReport, bench::Floors), String>;

static MEASURED: LazyLock<Measured> = LazyLock::new(|| {
    let root = bench::workspace_root();
    let (molecules, skipped) = bench::load_panel(&root).map_err(|e| e.to_string())?;
    let report = bench::measure(
        &molecules,
        &skipped,
        &root.join("apps/smellfish-rs/public/np_model.bin"),
        &root.join("apps/lipid-selecto-rs/public/lmsd_index.bin"),
    )
    .map_err(|e| e.to_string())?;
    let mk_local = std::fs::read_to_string(root.join("mk.local")).map_err(|e| e.to_string())?;
    Ok((report, bench::Floors::parse(&mk_local)))
});

fn measured() -> Result<&'static (bench::ParityReport, bench::Floors), String> {
    MEASURED.as_ref().map_err(Clone::clone)
}

#[test]
fn every_metric_has_a_floor_and_meets_it() -> Result<(), String> {
    let (report, floors) = measured()?;
    assert!(
        report.rdkit_parsed >= 900,
        "panel shrank: {}",
        report.rdkit_parsed
    );
    for (name, rate) in report.rates() {
        let floor = floors
            .get(name)
            .ok_or_else(|| format!("mk.local lacks SCIENCE_FLOOR_{name}_PERMILLE"))?;
        assert!(
            rate.permille() >= floor,
            "{name} regressed: {}‰ ({}/{}) is below the floor {floor}‰",
            rate.permille(),
            rate.hits,
            rate.total
        );
    }
    Ok(())
}

#[test]
fn parity_report_is_current() -> Result<(), String> {
    let (report, floors) = measured()?;
    let expected = bench::render_markdown(report, floors);
    let path = bench::workspace_root().join("docs/benchmarks/parity.md");
    let actual = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    assert!(
        actual == expected,
        "docs/benchmarks/parity.md is stale; run `cargo run -p bench --bin bench --release`"
    );
    Ok(())
}

#[test]
fn shipped_lmsd_index_names_the_manifest_release() -> Result<(), String> {
    let root = bench::workspace_root();
    let bytes = std::fs::read(root.join("apps/lipid-selecto-rs/public/lmsd_index.bin"))
        .map_err(|e| e.to_string())?;
    let index = lipid_core::lookup::LmsdIndex::from_bytes(&bytes).map_err(|e| e.to_string())?;
    let manifest =
        std::fs::read_to_string(root.join("data/manifest.toml")).map_err(|e| e.to_string())?;
    let lmsd = manifest
        .split("\n[")
        .find(|section| section.starts_with("lmsd]"))
        .ok_or("data/manifest.toml lacks [lmsd]")?;
    let sha = lmsd
        .lines()
        .find_map(|l| l.strip_prefix("sha256 = \""))
        .and_then(|v| v.strip_suffix('"'))
        .ok_or("[lmsd] lacks sha256")?;
    assert!(
        index.source().contains(sha) && index.source().contains("CC BY 4.0"),
        "lmsd_index.bin was not built from the manifest's LMSD release; \
         rerun `cargo run -p bench --bin build-lmsd-index --release`: {}",
        index.source()
    );
    Ok(())
}
