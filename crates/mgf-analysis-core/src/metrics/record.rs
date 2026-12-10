// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Observation folding, band counting, and high-error outlier tracking for `PrecursorStats`.

use super::stats::{PrecursorStats, sample_into};
use super::{
    ErrorMeasurement, HighErrorSmilesDetail, MAX_ECDF_POINTS, MAX_PLOT_POINTS, MDA_THRESHOLDS,
    PPM_THRESHOLDS, PlotPoint,
};
use crate::numeric::usize_to_f64;

const OUTLIER_DA: f64 = 0.01;

fn merge_opt<T>(slot: &mut Option<T>, incoming: Option<T>, prefer_incoming: bool) {
    if (prefer_incoming && incoming.is_some()) || (!prefer_incoming && slot.is_none()) {
        *slot = incoming;
    }
}

impl PrecursorStats {
    pub(crate) fn record_error(&mut self, obs: ErrorMeasurement<'_>) {
        if !obs.abs_error_da.is_finite()
            || !obs.abs_ppm.is_finite()
            || !obs.pepmass_header.is_finite()
        {
            return;
        }
        self.total_spectra += 1;
        self.spectra += 1;
        let n = usize_to_f64(self.spectra);

        if self.spectra == 1 {
            self.observed_precursor_min = obs.pepmass_header;
            self.observed_precursor_max = obs.pepmass_header;
        } else {
            self.observed_precursor_min = self.observed_precursor_min.min(obs.pepmass_header);
            self.observed_precursor_max = self.observed_precursor_max.max(obs.pepmass_header);
        }
        self.observed_precursor_mean += (obs.pepmass_header - self.observed_precursor_mean) / n;
        self.abs_error_da_mean += (obs.abs_error_da - self.abs_error_da_mean) / n;
        self.abs_error_ppm_mean += (obs.abs_ppm - self.abs_error_ppm_mean) / n;

        sample_into(
            obs.abs_error_da,
            &mut self.absolute_error_da_values,
            &mut self.absolute_error_da_sample_seen,
            MAX_ECDF_POINTS,
        );
        sample_into(
            obs.abs_ppm,
            &mut self.absolute_error_ppm_values,
            &mut self.absolute_error_ppm_sample_seen,
            MAX_ECDF_POINTS,
        );

        self.observed_precursor_median_tracker
            .push(obs.pepmass_header);
        self.abs_error_da_median_tracker.push(obs.abs_error_da);
        self.abs_error_ppm_median_tracker.push(obs.abs_ppm);
        self.observed_precursor_median = self.observed_precursor_median_tracker.median();
        self.abs_error_da_median = self.abs_error_da_median_tracker.median();
        self.abs_error_da_rms = self.abs_error_da_median_tracker.rms();
        self.abs_error_ppm_median = self.abs_error_ppm_median_tracker.median();
        self.abs_error_ppm_rms = self.abs_error_ppm_median_tracker.rms();

        self.tally_bands(obs.abs_error_da * 1000.0, obs.abs_ppm);
        self.record_outlier(&obs);

        sample_into(
            PlotPoint {
                adduct_family: obs.adduct_family,
                pepmass_header: obs.pepmass_header,
                ms2_precursor_peak: obs.ms2_precursor_peak,
                signed_error_da: obs.signed_error_da,
                signed_error_ppm: obs.ppm_error,
                expected_mass: obs.expected_mass,
            },
            &mut self.plot_points,
            &mut self.plot_point_stream_seen,
            MAX_PLOT_POINTS,
        );
    }

    const fn tally_bands(&mut self, abs_mda: f64, abs_ppm: f64) {
        let [m0, m1, m2, m3] = MDA_THRESHOLDS;
        let mda_counter = if abs_mda <= m0 {
            &mut self.within_0_1_mda
        } else if abs_mda <= m1 {
            &mut self.within_0_5_mda
        } else if abs_mda <= m2 {
            &mut self.within_1_mda
        } else if abs_mda <= m3 {
            &mut self.within_5_mda
        } else {
            &mut self.above_5_mda
        };
        *mda_counter = mda_counter.saturating_add(1);

        let [p0, p1, p2, p3] = PPM_THRESHOLDS;
        let ppm_counter = if abs_ppm <= p0 {
            &mut self.within_0_5_ppm
        } else if abs_ppm <= p1 {
            &mut self.within_1_ppm
        } else if abs_ppm <= p2 {
            &mut self.within_5_ppm
        } else if abs_ppm <= p3 {
            &mut self.within_10_ppm
        } else {
            &mut self.above_10_ppm
        };
        *ppm_counter = ppm_counter.saturating_add(1);
    }

    fn record_outlier(&mut self, obs: &ErrorMeasurement<'_>) {
        let Some(smiles) = obs.smiles.map(str::trim).filter(|s| !s.is_empty()) else {
            return;
        };
        if obs.abs_error_da <= OUTLIER_DA {
            return;
        }
        if let Some(detail) = self.high_error_smiles.get_mut(smiles) {
            detail.count = detail.count.saturating_add(1);
            let worse = obs.abs_error_da > detail.max_abs_error_da;
            if worse {
                detail.max_abs_error_da = obs.abs_error_da;
                detail.max_abs_error_ppm = Some(obs.abs_ppm);
            }
            merge_opt(&mut detail.calculated_mass, obs.calculated_mass, worse);
            merge_opt(&mut detail.expected_mass, obs.expected_mass, worse);
            merge_opt(&mut detail.adduct, obs.adduct.map(str::to_owned), worse);
            merge_opt(&mut detail.formula, obs.formula.map(str::to_owned), worse);
            merge_opt(
                &mut detail.observed_precursor_mz,
                Some(obs.pepmass_header),
                worse,
            );
            return;
        }
        self.high_error_smiles.insert(
            smiles.to_owned(),
            HighErrorSmilesDetail {
                count: 1,
                calculated_mass: obs.calculated_mass,
                expected_mass: obs.expected_mass,
                adduct: obs.adduct.map(str::to_owned),
                formula: obs.formula.map(str::to_owned),
                max_abs_error_da: obs.abs_error_da,
                max_abs_error_ppm: Some(obs.abs_ppm),
                observed_precursor_mz: Some(obs.pepmass_header),
            },
        );
    }
}
