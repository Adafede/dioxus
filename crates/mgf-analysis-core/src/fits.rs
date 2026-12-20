// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Both cross-validated fits of one file, and their byte encoding.
//!
//! The fits are the slowest step after reading a file: each one is six
//! Theil–Sen lines over up to 2,000 points. The page can send
//! [`encode_fit_request`] to a Web Worker, which answers with
//! [`fit_request`], and read the reply with [`decode_fit_response`]. Every
//! value is a little-endian `f64`, so counts are exact up to 2^53.

use std::fmt;

use stats_core::LineFit;

use crate::fragment_fit::{FragmentPoint, FragmentRecalibration, cross_validated_fragment_fit};
use crate::metrics::stats::PrecursorStats;
use crate::numeric::{floor_to_usize, usize_to_f64};
use crate::precursor_fit::{PrecursorRecalibration, precursor_fit_xy, precursor_xy};

/// Cross-validation folds of both fits.
pub const FIT_FOLDS: usize = 5;

/// The precursor and fragment fits of one file; `None` where too few points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileFits {
    /// Precursor `m/z` error against `m/z`.
    pub precursor: Option<PrecursorRecalibration>,
    /// Fragment error against `m/z`, from annotated peaks.
    pub fragment: Option<FragmentRecalibration>,
}

/// Both fits of `stats`, computed here.
#[must_use]
pub fn fit_file(stats: &PrecursorStats) -> FileFits {
    FileFits {
        precursor: precursor_fit_xy(&precursor_xy(&stats.plot_points), FIT_FOLDS),
        fragment: cross_validated_fragment_fit(&stats.fragment_points, FIT_FOLDS),
    }
}

/// A request or reply that does not decode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FitWireError(&'static str);

impl fmt::Display for FitWireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "malformed fit message: {}", self.0)
    }
}

impl std::error::Error for FitWireError {}

/// Reads `f64` values in order.
struct Values<'a>(std::slice::Iter<'a, [u8; 8]>);

impl<'a> Values<'a> {
    fn new(bytes: &'a [u8]) -> Result<Self, FitWireError> {
        let (values, rest) = bytes.as_chunks::<8>();
        if rest.is_empty() {
            Ok(Self(values.iter()))
        } else {
            Err(FitWireError("length is not a whole number of values"))
        }
    }

    fn next(&mut self) -> Result<f64, FitWireError> {
        let bytes = self.0.next().ok_or(FitWireError("ends early"))?;
        Ok(f64::from_le_bytes(*bytes))
    }

    fn count(&mut self, per_item: usize) -> Result<usize, FitWireError> {
        let n = floor_to_usize(self.next()?);
        if n.saturating_mul(per_item) > self.0.len() {
            return Err(FitWireError("count exceeds the message"));
        }
        Ok(n)
    }

    fn is_done(&self) -> bool {
        self.0.len() == 0
    }
}

fn put(out: &mut Vec<u8>, values: &[f64]) {
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// The points both fits of `stats` need.
#[must_use]
pub fn encode_fit_request(stats: &PrecursorStats) -> Vec<u8> {
    let precursor = precursor_xy(&stats.plot_points);
    let fragment = &stats.fragment_points;
    let mut out = Vec::with_capacity(8 * (2 + 2 * precursor.len() + 3 * fragment.len()));
    put(&mut out, &[usize_to_f64(precursor.len())]);
    for &xy in &precursor {
        put(&mut out, &<[f64; 2]>::from(xy));
    }
    put(&mut out, &[usize_to_f64(fragment.len())]);
    for p in fragment {
        put(&mut out, &[usize_to_f64(p.spectrum), p.mz, p.ppm]);
    }
    out
}

fn put_line(out: &mut Vec<u8>, line: &LineFit) {
    put(
        out,
        &[
            line.slope,
            line.intercept,
            line.residual_scale,
            usize_to_f64(line.n),
        ],
    );
}

fn read_line(v: &mut Values<'_>) -> Result<LineFit, FitWireError> {
    Ok(LineFit {
        slope: v.next()?,
        intercept: v.next()?,
        residual_scale: v.next()?,
        n: floor_to_usize(v.next()?),
    })
}

fn encode_fits(fits: &FileFits) -> Vec<u8> {
    let mut out = Vec::new();
    match &fits.precursor {
        Some(p) => {
            put(&mut out, &[1.0]);
            put_line(&mut out, &p.fit);
            put(
                &mut out,
                &[
                    usize_to_f64(p.spectra),
                    usize_to_f64(p.folds),
                    p.before_median_abs_ppm,
                    p.held_out_median_abs_ppm,
                ],
            );
        }
        None => put(&mut out, &[0.0]),
    }
    match &fits.fragment {
        Some(f) => {
            put(&mut out, &[1.0]);
            put_line(&mut out, &f.fit);
            put(
                &mut out,
                &[
                    usize_to_f64(f.points),
                    usize_to_f64(f.spectra),
                    usize_to_f64(f.folds),
                    f.before_median_abs_ppm,
                    f.held_out_median_abs_ppm,
                    usize_to_f64(f.residuals_ppm.len()),
                ],
            );
            for &residual in &f.residuals_ppm {
                put(&mut out, &<[f64; 3]>::from(residual));
            }
        }
        None => put(&mut out, &[0.0]),
    }
    out
}

/// Decodes a request from [`encode_fit_request`], fits both lines and
/// encodes the reply for [`decode_fit_response`].
///
/// # Errors
///
/// Returns [`FitWireError`] when the request is malformed.
pub fn fit_request(request: &[u8]) -> Result<Vec<u8>, FitWireError> {
    let mut v = Values::new(request)?;
    let n = v.count(2)?;
    let mut precursor = Vec::with_capacity(n);
    for _ in 0..n {
        precursor.push((v.next()?, v.next()?));
    }
    let n = v.count(3)?;
    let mut fragment = Vec::with_capacity(n);
    for _ in 0..n {
        fragment.push(FragmentPoint {
            spectrum: floor_to_usize(v.next()?),
            mz: v.next()?,
            ppm: v.next()?,
        });
    }
    if !v.is_done() {
        return Err(FitWireError("trailing values"));
    }
    Ok(encode_fits(&FileFits {
        precursor: precursor_fit_xy(&precursor, FIT_FOLDS),
        fragment: cross_validated_fragment_fit(&fragment, FIT_FOLDS),
    }))
}

fn present(v: &mut Values<'_>) -> Result<bool, FitWireError> {
    match v.next()? {
        0.0 => Ok(false),
        1.0 => Ok(true),
        _ => Err(FitWireError("bad presence flag")),
    }
}

/// Reads a reply from [`fit_request`].
///
/// # Errors
///
/// Returns [`FitWireError`] when the reply is malformed.
pub fn decode_fit_response(response: &[u8]) -> Result<FileFits, FitWireError> {
    let mut v = Values::new(response)?;
    let precursor = if present(&mut v)? {
        Some(PrecursorRecalibration {
            fit: read_line(&mut v)?,
            spectra: floor_to_usize(v.next()?),
            folds: floor_to_usize(v.next()?),
            before_median_abs_ppm: v.next()?,
            held_out_median_abs_ppm: v.next()?,
        })
    } else {
        None
    };
    let fragment = if present(&mut v)? {
        let fit = read_line(&mut v)?;
        let points = floor_to_usize(v.next()?);
        let spectra = floor_to_usize(v.next()?);
        let folds = floor_to_usize(v.next()?);
        let before_median_abs_ppm = v.next()?;
        let held_out_median_abs_ppm = v.next()?;
        let n = v.count(3)?;
        let mut residuals_ppm = Vec::with_capacity(n);
        for _ in 0..n {
            residuals_ppm.push((v.next()?, v.next()?, v.next()?));
        }
        Some(FragmentRecalibration {
            fit,
            points,
            spectra,
            folds,
            before_median_abs_ppm,
            held_out_median_abs_ppm,
            residuals_ppm,
        })
    } else {
        None
    };
    if !v.is_done() {
        return Err(FitWireError("trailing values"));
    }
    Ok(FileFits {
        precursor,
        fragment,
    })
}
