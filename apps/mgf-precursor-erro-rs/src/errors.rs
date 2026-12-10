// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Error types returned by SVG chart rendering routines.

use plotters::drawing::DrawingAreaErrorKind;

/// Error returned when an SVG plotting backend operation fails.
#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum PlotError {
    /// Underlying `plotters` drawing or presentation failure.
    #[error("SVG rendering failed: {0}")]
    Drawing(String),
}

impl<E: std::error::Error + Send + Sync> From<DrawingAreaErrorKind<E>> for PlotError {
    fn from(err: DrawingAreaErrorKind<E>) -> Self {
        Self::Drawing(err.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::PlotError;

    #[test]
    fn display_renders_message() {
        let err = PlotError::Drawing("bad layout".to_string());
        assert_eq!(
            err.to_string(),
            "SVG rendering failed: bad layout",
            "PlotError::Display should wrap the underlying message"
        );
    }
}
