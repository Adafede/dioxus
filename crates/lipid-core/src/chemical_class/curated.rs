// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Hand-curated, ordered LIPID MAPS main-class rules (`curated.rules`).
//!
//! These replace the evolved LMSD SMARTS as the fallback for structures that
//! are not in LMSD. The file format is documented at the top of
//! `curated.rules`; the first rule whose conditions hold assigns its class.

use std::sync::LazyLock;

use chematic::core::{Element, Molecule};
use chematic::smarts::{MatchConfig, QueryMolecule, has_match_with_config, parse_smarts};

const RULES_SOURCE: &str = include_str!("curated.rules");

/// One compiled rule.
pub(crate) struct CuratedRule {
    /// LMSD main-class code assigned on a match.
    pub(crate) code: String,
    all: Vec<QueryMolecule>,
    none: Vec<QueryMolecule>,
    carbons: (usize, usize),
}

/// Error in `curated.rules`, with its 1-based line number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RuleError {
    pub(crate) line: usize,
    pub(crate) message: String,
}

fn expand(text: &str, defines: &[(String, String)]) -> String {
    let mut out = text.to_string();
    for (name, value) in defines {
        out = out.replace(&format!("${name}"), value);
    }
    out
}

/// Parses rule-file text into compiled rules.
pub(crate) fn parse_rules(source: &str) -> Result<Vec<CuratedRule>, RuleError> {
    let mut defines: Vec<(String, String)> = Vec::new();
    let mut rules: Vec<CuratedRule> = Vec::new();
    for (i, raw) in source.lines().enumerate() {
        let line = i + 1;
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let (word, rest) = trimmed.split_once(' ').unwrap_or((trimmed, ""));
        let rest = expand(rest.trim(), &defines);
        let err = |message: String| RuleError { line, message };
        match word {
            "define" => {
                let (name, value) = rest
                    .split_once(' ')
                    .ok_or_else(|| err("define needs a name and a value".to_string()))?;
                defines.push((name.to_string(), value.trim().to_string()));
                // Longest names first, so `$CHAIN8` is not read as `$CHAIN` + `8`.
                defines.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
            }
            "rule" => rules.push(CuratedRule {
                code: rest,
                all: Vec::new(),
                none: Vec::new(),
                carbons: (0, usize::MAX),
            }),
            "all" | "none" | "carbons" => {
                let rule = rules
                    .last_mut()
                    .ok_or_else(|| err(format!("`{word}` before any rule")))?;
                if word == "carbons" {
                    let (lo, hi) = rest
                        .split_once("..")
                        .ok_or_else(|| err("carbons needs LO..HI".to_string()))?;
                    let bound = |s: &str, default: usize| {
                        if s.is_empty() {
                            Ok(default)
                        } else {
                            s.parse()
                                .map_err(|_| err(format!("bad carbon bound `{s}`")))
                        }
                    };
                    rule.carbons = (bound(lo, 0)?, bound(hi, usize::MAX)?);
                } else {
                    let query = parse_smarts(&rest)
                        .map_err(|e| err(format!("SMARTS `{rest}` does not parse: {e}")))?;
                    if word == "all" {
                        rule.all.push(query);
                    } else {
                        rule.none.push(query);
                    }
                }
            }
            other => return Err(err(format!("unknown keyword `{other}`"))),
        }
    }
    Ok(rules)
}

/// The built-in curated rules, compiled once.
pub(crate) fn curated_rules() -> &'static [CuratedRule] {
    static RULES: LazyLock<Vec<CuratedRule>> = LazyLock::new(|| {
        #[expect(
            clippy::expect_used,
            reason = "curated.rules is a compile-time asset; a test parses it"
        )]
        parse_rules(RULES_SOURCE).expect("built-in curated.rules must parse")
    });
    &RULES
}

/// Returns the LMSD main-class code of the first curated rule `molecule` satisfies.
#[must_use]
pub(crate) fn classify_curated(molecule: &Molecule) -> Option<&'static str> {
    let carbons = molecule
        .atoms()
        .filter(|(_, atom)| atom.element == Element::C)
        .count();
    // Aromatic rings arrive written either way (LMSD itself uses Kekulé
    // forms); the rules name aromatic atoms, so perceive them first.
    let mut perceived = molecule.clone();
    chematic::perception::aromatize(&mut perceived);
    let molecule = &perceived;
    let config = MatchConfig::default();
    curated_rules()
        .iter()
        .filter(|rule| rule.carbons.0 <= carbons && carbons <= rule.carbons.1)
        .find(|rule| {
            rule.all
                .iter()
                .all(|q| has_match_with_config(q, molecule, &config))
                && !rule
                    .none
                    .iter()
                    .any(|q| has_match_with_config(q, molecule, &config))
        })
        .map(|rule| rule.code.as_str())
}
