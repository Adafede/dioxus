// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Enforce the natural-product probability floors on the committed holdout.

#[test]
fn np_probability_meets_its_floors_on_the_holdout() -> Result<(), String> {
    let root = bench::workspace_root();
    let (calibration, failed) =
        bench::np::measure_holdout(&root, &root.join("apps/smellfish-rs/public/np_model.bin"))
            .map_err(|e| e.to_string())?;
    assert_eq!(failed, 0, "holdout rows failed to score");
    assert_eq!(calibration.count, 2000, "holdout sample changed size");
    let mk_local = std::fs::read_to_string(root.join("mk.local")).map_err(|e| e.to_string())?;
    let floors = bench::Floors::parse(&mk_local);
    for (name, measured) in [
        ("NP_AUC", calibration.auc_permille()),
        ("NP_BRIER_SKILL", calibration.brier_skill_permille()),
    ] {
        let floor = floors
            .get(name)
            .ok_or_else(|| format!("mk.local lacks SCIENCE_FLOOR_{name}_PERMILLE"))?;
        println!("{name}: {measured}‰ (floor {floor}‰)");
        assert!(
            measured >= floor,
            "{name} regressed: {measured}‰ < {floor}‰"
        );
    }
    Ok(())
}

#[test]
fn embedded_model_matches_the_benchmark_page() -> Result<(), String> {
    let root = bench::workspace_root();
    let page =
        std::fs::read_to_string(root.join("docs/benchmarks/np.md")).map_err(|e| e.to_string())?;
    let model = smellfish_core::np_probability::ProbabilityModel::embedded();
    let line = format!("| intercept | | | {:+.3} |", model.intercept);
    assert!(
        page.contains(&line),
        "docs/benchmarks/np.md and the embedded coefficients disagree; rerun `bench np`"
    );
    Ok(())
}
