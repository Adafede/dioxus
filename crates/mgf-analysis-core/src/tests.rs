// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

mod adduct;
mod fits;
mod fragment_fit;
mod generator;
mod ingestor;
mod mass;
mod metrics;
mod precursor_fit;
mod validation;

pub(crate) fn assert_close(actual: f64, expected: f64, tol: f64, label: &str) {
    let diff = (actual - expected).abs();
    assert!(
        diff < tol,
        "{label}: expected {expected:.7}, got {actual:.7}"
    );
}
