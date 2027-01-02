// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the json-count-rs project

//! RFC 8259 bare scalar and number validation.

use crate::error::JsonCountError;

/// Maximum length of a single bare scalar token (`64 KiB`).
const MAX_SCALAR_BYTES: usize = 65_536;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ScalarKind {
    #[default]
    Start,
    Literal {
        target: &'static [u8],
        pos: u8,
        count: u64,
    },
    Minus,
    Zero,
    Int,
    FracStart,
    Frac,
    ExpStart,
    ExpSign,
    Exp,
    Invalid,
}

/// Streaming O(1)-space RFC 8259 bare scalar (`null`, `true`, `false`, number) DFA.
///
/// Tracks token byte length so [`JsonCountError::ScalarTooLong`] retains exact
/// precedence over [`JsonCountError::InvalidBareScalar`] at `MAX_SCALAR_BYTES`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ScalarDfa {
    kind: ScalarKind,
    len: usize,
}

impl ScalarDfa {
    #[inline]
    pub(crate) const fn reset(&mut self) {
        self.kind = ScalarKind::Start;
        self.len = 0;
    }

    #[inline]
    pub(crate) const fn step(&mut self, byte: u8) -> Result<(), JsonCountError> {
        if self.len >= MAX_SCALAR_BYTES {
            return Err(JsonCountError::ScalarTooLong);
        }
        self.len += 1;
        self.kind = match self.kind {
            ScalarKind::Start => match byte {
                b'n' => ScalarKind::Literal {
                    target: b"null",
                    pos: 1,
                    count: 0,
                },
                b't' => ScalarKind::Literal {
                    target: b"true",
                    pos: 1,
                    count: 1,
                },
                b'f' => ScalarKind::Literal {
                    target: b"false",
                    pos: 1,
                    count: 1,
                },
                b'-' => ScalarKind::Minus,
                b'0' => ScalarKind::Zero,
                b'1'..=b'9' => ScalarKind::Int,
                _ => ScalarKind::Invalid,
            },
            ScalarKind::Literal { target, pos, count } => {
                let matched = matches!(
                    (target, pos, byte),
                    (b"null", 1, b'u')
                        | (b"null", 2..=3, b'l')
                        | (b"true", 1, b'r')
                        | (b"true", 2, b'u')
                        | (b"true", 3, b'e')
                        | (b"false", 1, b'a')
                        | (b"false", 2, b'l')
                        | (b"false", 3, b's')
                        | (b"false", 4, b'e')
                );
                if matched {
                    ScalarKind::Literal {
                        target,
                        pos: pos + 1,
                        count,
                    }
                } else {
                    ScalarKind::Invalid
                }
            }
            ScalarKind::Minus => match byte {
                b'0' => ScalarKind::Zero,
                b'1'..=b'9' => ScalarKind::Int,
                _ => ScalarKind::Invalid,
            },
            ScalarKind::Zero => match byte {
                b'.' => ScalarKind::FracStart,
                b'e' | b'E' => ScalarKind::ExpStart,
                _ => ScalarKind::Invalid,
            },
            ScalarKind::Int => match byte {
                b'0'..=b'9' => ScalarKind::Int,
                b'.' => ScalarKind::FracStart,
                b'e' | b'E' => ScalarKind::ExpStart,
                _ => ScalarKind::Invalid,
            },
            ScalarKind::FracStart | ScalarKind::Frac => match byte {
                b'0'..=b'9' => ScalarKind::Frac,
                b'e' | b'E' if matches!(self.kind, ScalarKind::Frac) => ScalarKind::ExpStart,
                _ => ScalarKind::Invalid,
            },
            ScalarKind::ExpStart => match byte {
                b'+' | b'-' => ScalarKind::ExpSign,
                b'0'..=b'9' => ScalarKind::Exp,
                _ => ScalarKind::Invalid,
            },
            ScalarKind::ExpSign | ScalarKind::Exp => match byte {
                b'0'..=b'9' => ScalarKind::Exp,
                _ => ScalarKind::Invalid,
            },
            ScalarKind::Invalid => ScalarKind::Invalid,
        };
        Ok(())
    }

    #[inline]
    pub(crate) const fn finish(self) -> Result<u64, JsonCountError> {
        match self.kind {
            ScalarKind::Literal { target, pos, count } if (pos as usize) == target.len() => {
                Ok(count)
            }
            ScalarKind::Zero | ScalarKind::Int | ScalarKind::Frac | ScalarKind::Exp => Ok(1),
            _ => Err(JsonCountError::InvalidBareScalar),
        }
    }
}
