// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Streaming `RecalibrationStats` accumulation, moment summarization, and reservoir slots.

use super::model::{MomentAcc, RecalibrationMeasurement, RecalibrationStats};
use crate::numeric::{reservoir_index, usize_to_f64, write_reservoir_slot};

#[derive(Clone, Copy)]
enum SlotOp {
    Push,
    Overwrite(usize),
}

fn all_finite(vals: &[f64]) -> bool {
    vals.iter().all(|v| v.is_finite())
}

fn choose_slot(samples: &mut usize, total: usize, cap: usize) -> Option<SlotOp> {
    if *samples < cap {
        *samples += 1;
        Some(SlotOp::Push)
    } else {
        let idx = reservoir_index(total);
        (idx < cap).then_some(SlotOp::Overwrite(idx))
    }
}

fn store_slot(series: &mut Vec<f64>, op: SlotOp, val: f64) {
    match op {
        SlotOp::Push => series.push(val),
        SlotOp::Overwrite(idx) => write_reservoir_slot(series, idx, val),
    }
}

impl MomentAcc {
    fn add(&mut self, val: f64) {
        if !val.is_finite() {
            return;
        }
        self.n += 1;
        self.sum += val;
        let mag = val.abs();
        self.sum_abs += mag;
        self.sum_sq = val.mul_add(val, self.sum_sq);
        self.max_abs = self.max_abs.max(mag);
    }

    fn summarize(self, fallback: &[f64]) -> (f64, f64, f64, f64) {
        let acc = if self.n == 0 {
            let mut rebuilt = Self::default();
            for &v in fallback {
                rebuilt.add(v);
            }
            rebuilt
        } else {
            self
        };
        if acc.n == 0 {
            return (0.0, 0.0, 0.0, 0.0);
        }
        let denom = usize_to_f64(acc.n);
        (
            acc.sum / denom,
            (acc.sum_sq / denom).sqrt(),
            acc.sum_abs / denom,
            acc.max_abs,
        )
    }
}

impl RecalibrationStats {
    /// Creates an empty diagnostic accumulator.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a pre/post error pair into streaming moments and reservoirs.
    pub fn push_error(
        &mut self,
        error_ppm_before: f64,
        error_ppm_after: f64,
        error_da_before: f64,
        error_da_after: f64,
        adduct_family: Option<&str>,
        max_samples: usize,
    ) {
        if !all_finite(&[
            error_ppm_before,
            error_ppm_after,
            error_da_before,
            error_da_after,
        ]) {
            return;
        }
        self.total_count += 1;
        self.before_acc.add(error_ppm_before);
        self.after_acc.add(error_ppm_after);
        if let Some(op) = choose_slot(&mut self.sample_count, self.total_count, max_samples) {
            store_slot(&mut self.error_ppm_before, op, error_ppm_before);
            store_slot(&mut self.error_ppm_after, op, error_ppm_after);
            store_slot(&mut self.error_da_before, op, error_da_before);
            store_slot(&mut self.error_da_after, op, error_da_after);
        }
        if let Some(family) = adduct_family {
            self.push_adduct(family, error_ppm_before);
        }
    }

    pub(crate) fn push_measurement(&mut self, m: RecalibrationMeasurement<'_>) {
        if !all_finite(&[
            m.error_ppm_ms1,
            m.error_ppm_before,
            m.error_ppm_after,
            m.error_da_ms1,
            m.error_da_before,
            m.error_da_after,
        ]) {
            return;
        }
        self.total_count += 1;
        self.before_acc.add(m.error_ppm_before);
        self.after_acc.add(m.error_ppm_after);
        if let Some(op) = choose_slot(&mut self.sample_count, self.total_count, m.max_samples) {
            store_slot(&mut self.error_ppm_ms1, op, m.error_ppm_ms1);
            store_slot(&mut self.error_ppm_before, op, m.error_ppm_before);
            store_slot(&mut self.error_ppm_after, op, m.error_ppm_after);
            store_slot(&mut self.error_da_ms1, op, m.error_da_ms1);
            store_slot(&mut self.error_da_before, op, m.error_da_before);
            store_slot(&mut self.error_da_after, op, m.error_da_after);
        }
        if let Some(family) = m.adduct_family {
            self.push_adduct(family, m.error_ppm_before);
        }
    }

    fn push_adduct(&mut self, family: &str, err_ppm: f64) {
        if let Some(list) = self.error_by_adduct_before.get_mut(family) {
            list.push(err_ppm);
        } else {
            self.error_by_adduct_before
                .insert(family.to_owned(), vec![err_ppm]);
        }
    }

    /// Computes final mean, MAE, RMS, and max-abs error summaries in ppm.
    pub fn compute_statistics(&mut self) {
        (
            self.mean_error_ppm_before,
            self.rms_error_ppm_before,
            self.mae_error_ppm_before,
            self.max_abs_error_ppm_before,
        ) = self.before_acc.summarize(&self.error_ppm_before);
        (
            self.mean_error_ppm_after,
            self.rms_error_ppm_after,
            self.mae_error_ppm_after,
            self.max_abs_error_ppm_after,
        ) = self.after_acc.summarize(&self.error_ppm_after);
    }

    /// MAE reduction in ppm (`before - after`).
    #[must_use]
    pub const fn mean_error_improvement_ppm(&self) -> f64 {
        self.mae_error_ppm_before - self.mae_error_ppm_after
    }

    /// RMS error reduction in ppm (`before - after`).
    #[must_use]
    pub const fn rms_error_improvement_ppm(&self) -> f64 {
        self.rms_error_ppm_before - self.rms_error_ppm_after
    }
}
