// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Rewriting MGF text with fragment `m/z` values corrected by a
//! [`FragmentRecalibration`](crate::FragmentRecalibration), and the MS2
//! precursor-peak lookup shared with the ingestor.

pub(crate) mod generator;

pub(crate) mod parsing {
    use crate::numeric::da_to_ppm;

    pub(super) fn parse_fragment_prefix(line: &str) -> Option<(f64, f64)> {
        let mut cols = line.split_whitespace();
        let mz = cols
            .next()?
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v > 0.0)?;
        let intensity = cols
            .next()?
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v >= 0.0)?;
        Some((mz, intensity))
    }

    // Selects closest MS2 peak within 0.02 Da and 100 ppm of header PEPMASS.
    #[must_use]
    pub(crate) fn closest_ms2_precursor_mz(
        mzs: impl IntoIterator<Item = f64>,
        pepmass: f64,
    ) -> Option<f64> {
        if !pepmass.is_finite() || pepmass <= 0.0 {
            return None;
        }
        let mut chosen: Option<(f64, f64)> = None;
        for mz in mzs {
            let da = (mz - pepmass).abs();
            if da <= 0.02
                && da_to_ppm(da, pepmass) <= 100.0
                && chosen.is_none_or(|(_, best)| da < best)
            {
                chosen = Some((mz, da));
            }
        }
        chosen.map(|(mz, _)| mz)
    }
}
