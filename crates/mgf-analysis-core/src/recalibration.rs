// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! MS2 fragment recalibration models, precursor matching, and per-peak correction.

pub(crate) mod generator;

pub(crate) mod types {
    /// Shrinkage weight `lambda` clamped to `[0.0, 1.0]`.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct ShrinkageLambda(f64);

    impl ShrinkageLambda {
        const DEFAULT_WEIGHT: Self = Self(0.5);
        #[cfg(test)]
        pub(crate) const FULL: Self = Self(1.0);

        /// Clamps finite values into `[0.0, 1.0]`, mapping non-finite inputs to `0.0`.
        #[must_use]
        pub const fn clamped(raw: f64) -> Self {
            if !raw.is_finite() || raw < 0.0 {
                Self(0.0)
            } else if raw > 1.0 {
                Self(1.0)
            } else {
                Self(raw)
            }
        }

        /// Returns the validated scalar in `[0.0, 1.0]`.
        #[must_use]
        pub const fn get(self) -> f64 {
            self.0
        }
    }

    impl Default for ShrinkageLambda {
        fn default() -> Self {
            Self::DEFAULT_WEIGHT
        }
    }

    /// Precursor-driven MS2 fragment calibration model.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub enum CalibrationModel {
        /// Recalibration disabled.
        #[default]
        None,
        /// Multiplicative ppm scaling (Orbitrap-style).
        OrbitrapPPM {
            /// Correction weight in `[0.0, 1.0]`.
            lambda: ShrinkageLambda,
        },
        /// Additive Da shift (TOF-style).
        TOFDa {
            /// Correction weight in `[0.0, 1.0]`.
            lambda: ShrinkageLambda,
        },
    }

    impl CalibrationModel {
        /// Builds an [`OrbitrapPPM`](Self::OrbitrapPPM) model with clamped `lambda`.
        #[must_use]
        pub const fn orbitrap(lambda: f64) -> Self {
            Self::OrbitrapPPM {
                lambda: ShrinkageLambda::clamped(lambda),
            }
        }

        /// Builds a [`TOFDa`](Self::TOFDa) model with clamped `lambda`.
        #[must_use]
        pub const fn tof(lambda: f64) -> Self {
            Self::TOFDa {
                lambda: ShrinkageLambda::clamped(lambda),
            }
        }

        /// Replaces `lambda` when active; returns [`None`](Self::None) unchanged.
        #[must_use]
        pub const fn with_lambda(self, lambda: ShrinkageLambda) -> Self {
            match self {
                Self::None => Self::None,
                Self::OrbitrapPPM { .. } => Self::OrbitrapPPM { lambda },
                Self::TOFDa { .. } => Self::TOFDa { lambda },
            }
        }

        /// Returns `true` for any active calibration model.
        #[must_use]
        pub const fn is_active(&self) -> bool {
            !matches!(self, Self::None)
        }

        /// Returns the active [`ShrinkageLambda`], if any.
        #[must_use]
        pub const fn shrinkage(&self) -> Option<ShrinkageLambda> {
            match *self {
                Self::None => None,
                Self::OrbitrapPPM { lambda } | Self::TOFDa { lambda } => Some(lambda),
            }
        }

        /// Returns the active scalar `lambda`, if any.
        #[must_use]
        pub const fn lambda(&self) -> Option<f64> {
            match *self {
                Self::None => None,
                Self::OrbitrapPPM { lambda } | Self::TOFDa { lambda } => Some(lambda.get()),
            }
        }
    }

    /// Single MS2 fragment peak (`m/z`, `intensity`).
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Peak {
        /// Mass-to-charge ratio.
        pub mz: f64,
        /// Peak intensity.
        pub intensity: f64,
    }

    impl Peak {
        /// Creates a peak with the given `mz` and `intensity`.
        #[must_use]
        pub const fn new(mz: f64, intensity: f64) -> Self {
            Self { mz, intensity }
        }
    }
}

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

pub(crate) mod calibration {
    use super::types::CalibrationModel;

    // Applies `model` to a single fragment m/z using delta = precursor_ms2 - precursor_ms1.
    #[must_use]
    pub(crate) fn recalibrate_fragment_mz(
        mz: f64,
        delta: f64,
        pepmass: f64,
        model: CalibrationModel,
    ) -> f64 {
        if !mz.is_finite() || !delta.is_finite() || mz <= 0.0 {
            return mz;
        }
        match model {
            CalibrationModel::None => mz,
            CalibrationModel::TOFDa { lambda } => {
                let corrected = lambda.get().mul_add(-delta, mz);
                if corrected.is_finite() && corrected > 0.0 {
                    corrected
                } else {
                    mz
                }
            }
            CalibrationModel::OrbitrapPPM { lambda } => {
                if !pepmass.is_finite() || pepmass <= 0.0 {
                    return mz;
                }
                let denom = lambda.get().mul_add(delta / pepmass, 1.0);
                if denom.is_finite() && denom > 0.0 {
                    mz / denom
                } else {
                    mz
                }
            }
        }
    }
}
