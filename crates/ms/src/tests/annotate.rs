// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

use crate::{Formula, Tolerance, annotate_spectrum, candidates};

fn f(text: &str) -> Formula {
    text.parse()
        .unwrap_or_else(|err| unreachable!("{text} must parse: {err}"))
}

#[test]
fn caffeine_fragments_get_their_textbook_formulas() {
    // [M+H]+ of caffeine and its main CID fragments (MassBank).
    let ion = f("C8H11N4O2");
    let peaks = [
        (195.0877, 100.0),
        (138.0662, 80.0),
        (110.0713, 20.0),
        (123.0000, 5.0),
    ];
    let spectrum = annotate_spectrum(&ion, 1, &peaks, Tolerance::default());
    let best: Vec<String> = spectrum
        .peaks
        .iter()
        .map(|p| {
            p.best()
                .map_or_else(|| "-".to_string(), |c| c.formula.to_string())
        })
        .collect();
    assert_eq!(best, ["C8H11N4O2", "C6H8N3O", "C5H8N3", "-"]);
    assert!(
        spectrum
            .peaks
            .iter()
            .take(3)
            .all(crate::PeakAnnotation::is_unique)
    );
    let explained = spectrum.explained_intensity();
    assert!((explained - 200.0 / 205.0).abs() < 1e-12, "{explained}");
    assert_eq!(spectrum.unique().count(), 3);
}

#[test]
fn candidates_are_sub_formulas_within_tolerance() {
    let ion = f("C27H47O");
    let tolerance = Tolerance {
        ppm: 20.0,
        da: 0.005,
    };
    for mz in [369.3516, 161.1325, 147.1168, 95.0855] {
        let found = candidates(&ion, 1, mz, tolerance);
        assert!(!found.is_empty(), "{mz}");
        for c in &found {
            assert!(c.formula.is_subformula_of(&ion));
            assert!((c.mz - mz).abs() <= tolerance.at(mz) + 1e-9);
            assert!(c.rdbe >= -0.5);
        }
        let first = found.first().map(|c| c.even_electron);
        assert_eq!(first, Some(true), "{mz}");
    }
}

#[test]
fn negative_mode_adds_the_electron_mass() {
    // [M-H]- of citric acid and its decarboxylated, dehydrated fragment.
    let ion = f("C6H7O7");
    let found = candidates(&ion, -1, 111.0088, Tolerance::default());
    let best = found.first().map(|c| c.formula.to_string());
    assert_eq!(best.as_deref(), Some("C5H3O3"));
}

#[test]
fn nonsense_inputs_give_no_candidates() {
    let ion = f("C8H11N4O2");
    assert_eq!(
        candidates(&ion, 0, 138.0662, Tolerance::default()),
        Vec::new()
    );
    assert_eq!(
        candidates(&ion, 1, f64::NAN, Tolerance::default()),
        Vec::new()
    );
    assert_eq!(candidates(&ion, 1, -5.0, Tolerance::default()), Vec::new());
    assert_eq!(candidates(&ion, 1, 500.0, Tolerance::default()), Vec::new());
    let empty = annotate_spectrum(&ion, 1, &[], Tolerance::default());
    assert!(empty.explained_intensity().abs() < f64::EPSILON);
}
