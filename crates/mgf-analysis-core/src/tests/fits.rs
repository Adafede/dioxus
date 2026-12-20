// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

use crate::{
    AdductFamily, FileFits, FitWireError, FragmentPoint, PlotPoint, PrecursorStats,
    decode_fit_response, encode_fit_request, fit_file, fit_request,
};

fn stats_with_points() -> PrecursorStats {
    let mut stats = PrecursorStats::default();
    stats.plot_points = (0..60_u32)
        .map(|i| {
            let mz = f64::from(i).mul_add(15.0, 150.0);
            let ppm = mz.mul_add(0.004, 1.0) + if i % 2 == 0 { 0.2 } else { -0.2 };
            PlotPoint {
                adduct_family: AdductFamily::Protonated,
                pepmass_header: mz,
                ms2_precursor_peak: None,
                signed_error_da: ppm * mz * 1e-6,
                signed_error_ppm: ppm,
                expected_mass: None,
            }
        })
        .collect();
    stats.plot_points.push(PlotPoint {
        signed_error_ppm: f64::NAN,
        ..stats.plot_points.first().copied().unwrap_or(PlotPoint {
            adduct_family: AdductFamily::Protonated,
            pepmass_header: 0.0,
            ms2_precursor_peak: None,
            signed_error_da: 0.0,
            signed_error_ppm: 0.0,
            expected_mass: None,
        })
    });
    stats.fragment_points = (0..30_u32)
        .flat_map(|s| {
            (0..5_u32).map(move |k| {
                let mz = f64::from(k).mul_add(70.0, 90.0);
                FragmentPoint {
                    spectrum: s as usize,
                    mz,
                    ppm: mz.mul_add(0.01, 3.0) + f64::from(s % 3) * 0.1,
                }
            })
        })
        .collect();
    stats
}

#[test]
fn worker_round_trip_equals_fitting_on_the_page() {
    let stats = stats_with_points();
    let local = fit_file(&stats);
    assert!(local.precursor.is_some(), "60 spectra give a precursor fit");
    assert!(local.fragment.is_some(), "30 spectra give a fragment fit");
    let reply = fit_request(&encode_fit_request(&stats)).unwrap_or_default();
    assert_eq!(
        decode_fit_response(&reply),
        Ok(local),
        "same fits either way"
    );
}

#[test]
fn too_few_points_round_trip_as_no_fit() {
    let empty = PrecursorStats::default();
    let reply = fit_request(&encode_fit_request(&empty)).unwrap_or_default();
    assert_eq!(decode_fit_response(&reply), Ok(FileFits::default()));
}

#[test]
fn malformed_messages_are_rejected() {
    let request = encode_fit_request(&stats_with_points());
    let cut = request.get(..request.len() - 8).unwrap_or_default();
    assert!(fit_request(cut).is_err(), "a missing value");
    assert!(
        fit_request(request.get(..request.len() - 3).unwrap_or_default()).is_err(),
        "a partial value"
    );
    let mut longer = request.clone();
    longer.extend_from_slice(&0.0_f64.to_le_bytes());
    assert!(fit_request(&longer).is_err(), "a trailing value");
    let mut huge = request;
    huge.splice(0..8, 1e12_f64.to_le_bytes());
    assert!(fit_request(&huge).is_err(), "a count beyond the message");
    assert_eq!(
        decode_fit_response(&2.0_f64.to_le_bytes()).map_err(|e: FitWireError| e.to_string()),
        Err("malformed fit message: bad presence flag".to_owned())
    );
}
