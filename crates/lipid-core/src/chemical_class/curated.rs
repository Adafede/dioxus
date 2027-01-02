// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Hand-curated, ordered LIPID MAPS main-class rules (`curated.rules`).
//!
//! These replace the evolved LMSD SMARTS as the fallback for structures that
//! are not in LMSD. The file format is documented at the top of
//! `curated.rules`; the first rule whose conditions hold assigns its class.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

use chematic::core::{BondOrder, Element, Molecule};
use chematic::smarts::{MatchConfig, QueryMolecule, has_match_with_config, parse_smarts};

const RULES_SOURCE: &str = include_str!("curated.rules");

/// One compiled rule referencing deduplicated query indices.
pub(crate) struct CuratedRule {
    /// LMSD main-class code assigned on a match.
    pub(crate) code: String,
    all: Vec<usize>,
    none: Vec<usize>,
    carbons: (usize, usize),
}

/// Deduplicated rule set compiled from `curated.rules`.
struct CuratedRuleSet {
    rules: Vec<CuratedRule>,
    queries: Vec<QueryMolecule>,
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

/// Parses rule-file text into a deduplicated compiled rule set.
fn parse_rule_set(source: &str) -> Result<CuratedRuleSet, RuleError> {
    let mut defines: Vec<(String, String)> = Vec::new();
    let mut rules: Vec<CuratedRule> = Vec::new();
    let mut queries: Vec<QueryMolecule> = Vec::new();
    let mut query_ids: HashMap<String, usize> = HashMap::new();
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
                    let id = if let Some(&existing) = query_ids.get(&rest) {
                        existing
                    } else {
                        let query = parse_smarts(&rest)
                            .map_err(|e| err(format!("SMARTS `{rest}` does not parse: {e}")))?;
                        let next_id = queries.len();
                        queries.push(query);
                        query_ids.insert(rest, next_id);
                        next_id
                    };
                    if word == "all" {
                        rule.all.push(id);
                    } else {
                        rule.none.push(id);
                    }
                }
            }
            other => return Err(err(format!("unknown keyword `{other}`"))),
        }
    }
    Ok(CuratedRuleSet { rules, queries })
}

#[cfg(test)]
pub(crate) fn parse_rules(source: &str) -> Result<Vec<CuratedRule>, RuleError> {
    parse_rule_set(source).map(|set| set.rules)
}

/// The built-in curated rule set, compiled once.
fn curated_rule_set() -> &'static CuratedRuleSet {
    static RULES: LazyLock<CuratedRuleSet> = LazyLock::new(|| {
        #[expect(
            clippy::expect_used,
            reason = "curated.rules is a compile-time asset; a test parses it"
        )]
        parse_rule_set(RULES_SOURCE).expect("built-in curated.rules must parse")
    });
    &RULES
}

#[cfg(test)]
pub(crate) fn curated_rules() -> &'static [CuratedRule] {
    &curated_rule_set().rules
}

fn eval_query(
    set: &CuratedRuleSet,
    query_id: usize,
    molecule: &Molecule,
    config: &MatchConfig,
    memo: &mut [u8],
) -> bool {
    if let Some(&cached) = memo.get(query_id)
        && cached != 0
    {
        return cached == 2;
    }
    let Some(query) = set.queries.get(query_id) else {
        return false;
    };
    let matched = has_match_with_config(query, molecule, config);
    if let Some(slot) = memo.get_mut(query_id) {
        *slot = if matched { 2 } else { 1 };
    }
    matched
}

fn needs_aromatize(molecule: &Molecule) -> bool {
    let mut has_aromatic = false;
    for (_, atom) in molecule.atoms() {
        has_aromatic |= atom.aromatic;
    }
    if has_aromatic {
        return true;
    }
    let mut bonds = 0usize;
    for (_, bond) in molecule.bonds() {
        if bond.order == BondOrder::Aromatic {
            return true;
        }
        bonds += 1;
    }
    // Any molecule with E >= V has at least one cycle (since C >= 1).
    bonds >= molecule.atom_count()
}

fn classify_with_set<'a>(
    set: &'a CuratedRuleSet,
    molecule: &Molecule,
    carbons: usize,
) -> Option<&'a str> {
    let config = MatchConfig::default();
    let mut stack_memo = [0u8; 128];
    let mut heap_memo: Vec<u8>;
    let memo: &mut [u8] = if set.queries.len() <= stack_memo.len() {
        &mut stack_memo
    } else {
        heap_memo = vec![0u8; set.queries.len()];
        &mut heap_memo
    };
    set.rules
        .iter()
        .filter(|rule| rule.carbons.0 <= carbons && carbons <= rule.carbons.1)
        .find(|rule| {
            rule.all
                .iter()
                .all(|&id| eval_query(set, id, molecule, &config, memo))
                && !rule
                    .none
                    .iter()
                    .any(|&id| eval_query(set, id, molecule, &config, memo))
        })
        .map(|rule| rule.code.as_str())
}

/// Returns the LMSD main-class code of the first curated rule `molecule` satisfies.
#[must_use]
pub(crate) fn classify_curated(molecule: &Molecule) -> Option<&'static str> {
    let carbons = molecule
        .atoms()
        .filter(|(_, atom)| atom.element == Element::C)
        .count();
    // Aromatic rings arrive written either way (LMSD itself uses Kekulé
    // forms); skip cloning and aromatization when acyclic with no aromatic flags.
    let perceived: Cow<'_, Molecule> = if needs_aromatize(molecule) {
        let mut owned = molecule.clone();
        chematic::perception::aromatize(&mut owned);
        Cow::Owned(owned)
    } else {
        Cow::Borrowed(molecule)
    };
    classify_with_set(curated_rule_set(), &perceived, carbons)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chem_depict::parse_smiles_safe;
    use chematic::core::{Atom, MoleculeBuilder};

    #[test]
    fn curated_memo_handles_missing_query_and_large_rule_sets() -> Result<(), String> {
        use std::fmt::Write as _;

        // Make >128 distinct queries using carbon chain lengths 1..=130.
        let mut big = String::new();
        for i in 1..=130_usize {
            let _ = writeln!(big, "rule C{i}\nall {}", "C".repeat(i));
        }
        let set = parse_rule_set(&big).map_err(|e| e.message)?;
        assert!(set.queries.len() > 128, "synthetic set exceeds stack memo");

        let mol = parse_smiles_safe("c1ccccc1").map_err(|e| e.to_string())?;
        assert!(
            needs_aromatize(&mol),
            "aromatic benzene requires aromatization"
        );
        // Also cover BondOrder::Aromatic when atoms themselves are not flagged aromatic.
        let mut b = MoleculeBuilder::new();
        let a0 = b.add_atom(Atom::new(Element::C));
        let a1 = b.add_atom(Atom::new(Element::C));
        b.add_bond(a0, a1, BondOrder::Aromatic)
            .map_err(|e| format!("{e:?}"))?;
        assert!(
            needs_aromatize(&b.build()),
            "aromatic bond triggers needs_aromatize even with non-aromatic atoms"
        );

        let config = MatchConfig::default();
        let mut memo = vec![0u8; 4];
        assert!(
            !eval_query(&set, 999, &mol, &config, &mut memo),
            "out-of-range query_id returns false"
        );
        assert!(
            classify_with_set(&set, &mol, 6).is_none(),
            "heap memo path executes cleanly on >128 query rule set"
        );
        Ok(())
    }
}
