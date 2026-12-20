// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Compiles Ertl's functional-group and substituent labels into SMARTS plus
//! per-atom facts used for exact matching.
//!
//! Ertl writes his tables in a SMILES dialect: `[R]` is an attached carbon
//! (functional groups) or the ring atom a substituent hangs from
//! (substituents); `[Cal]` and `[Car]` are an aliphatic or aromatic carbon
//! next to a one-atom group; `[Oar]`, `[Nar]`, `[Sar]` (and `+` forms) are
//! aromatic heteroatoms. Every other atom is written as it appears, so an
//! organic-subset atom is neutral and carries the hydrogens the label does
//! not replace with `[R]`.

use std::collections::BTreeMap;

use chematic::smarts::{QueryMolecule, parse_smarts};

/// Role of one label atom in the exact-match test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// Atom that must belong to the matched group or substituent.
    Core,
    /// Carbon next to a functional group (`[R]`, `[Cal]`, `[Car]`).
    Environment,
    /// Ring atom a substituent is attached to (`[R]` in substituent labels).
    Anchor,
}

/// Facts about one label atom, in label order (the SMARTS atom order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PatternAtom {
    pub(crate) role: Role,
    pub(crate) atomic_number: u8,
    pub(crate) aromatic: bool,
    pub(crate) charge: i8,
    /// Number of label bonds at this atom.
    pub(crate) degree: usize,
    /// Carbon double-bonded to O or S inside the label: Ertl writes all of
    /// its carbon neighbours, so its heavy degree is exact.
    pub(crate) acyl_carbon: bool,
}

/// Element, aromaticity and charge: the key that pairs a molecule's group
/// with the labels that could describe it.
pub(crate) type AtomKey = (u8, bool, i8);

/// One compiled label.
#[derive(Debug)]
pub(crate) struct CompiledPattern {
    pub(crate) label: String,
    pub(crate) query: QueryMolecule,
    pub(crate) atoms: Vec<PatternAtom>,
}

impl CompiledPattern {
    /// Sorted keys of the core atoms.
    pub(crate) fn core_signature(&self) -> Vec<AtomKey> {
        let mut keys: Vec<AtomKey> = self
            .atoms
            .iter()
            .filter(|a| a.role == Role::Core)
            .map(|a| (a.atomic_number, a.aromatic, a.charge))
            .collect();
        keys.sort_unstable();
        keys
    }
}

/// Which table a label comes from; decides what `[R]` means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LabelKind {
    FunctionalGroup,
    Substituent,
}

struct AtomToken {
    smarts: String,
    atom: PatternAtom,
}

fn element(symbol: &str) -> Option<(u8, bool)> {
    let aromatic = symbol.starts_with(|c: char| c.is_ascii_lowercase());
    let z = match symbol.to_ascii_lowercase().as_str() {
        "b" => 5,
        "c" => 6,
        "n" => 7,
        "o" => 8,
        "f" => 9,
        "p" => 15,
        "s" => 16,
        "cl" => 17,
        "br" => 35,
        "i" => 53,
        _ => return None,
    };
    Some((z, aromatic))
}

const fn atom(role: Role, atomic_number: u8, aromatic: bool, charge: i8) -> PatternAtom {
    PatternAtom {
        role,
        atomic_number,
        aromatic,
        charge,
        degree: 0,
        acyl_carbon: false,
    }
}

fn bracket_token(content: &str, kind: LabelKind) -> Option<AtomToken> {
    let (smarts, atom) = match content {
        "R" => match kind {
            LabelKind::FunctionalGroup => {
                ("[#6]".to_string(), atom(Role::Environment, 6, false, 0))
            }
            LabelKind::Substituent => ("[R]".to_string(), atom(Role::Anchor, 0, false, 0)),
        },
        "Cal" => ("[C]".to_string(), atom(Role::Environment, 6, false, 0)),
        "Car" => ("[c]".to_string(), atom(Role::Environment, 6, true, 0)),
        "Oar" => ("[o+0]".to_string(), atom(Role::Core, 8, true, 0)),
        "Nar" => ("[n+0]".to_string(), atom(Role::Core, 7, true, 0)),
        "Sar" => ("[s+0]".to_string(), atom(Role::Core, 16, true, 0)),
        "Oar+" => ("[o+]".to_string(), atom(Role::Core, 8, true, 1)),
        "Nar+" => ("[n+]".to_string(), atom(Role::Core, 7, true, 1)),
        other => {
            let charge_start = other.find(['+', '-']).unwrap_or(other.len());
            let head = &other[..charge_start];
            // An explicit hydrogen count (`[nH]`, `[CH+]`) stays in the
            // SMARTS as a constraint; only the element is read here.
            let symbol = head
                .strip_suffix('H')
                .or_else(|| head.strip_suffix("H2"))
                .or_else(|| head.strip_suffix("H3"))
                .unwrap_or(head);
            let (z, aromatic) = element(symbol)?;
            let charge = match &other[charge_start..] {
                "" => 0,
                "+" => 1,
                "-" => -1,
                _ => return None,
            };
            (
                format!("[{other}{}]", if charge == 0 { "+0" } else { "" }),
                atom(Role::Core, z, aromatic, charge),
            )
        }
    };
    Some(AtomToken { smarts, atom })
}

/// One lexical item of a label.
enum Lexeme {
    Atom(AtomToken),
    Open,
    Close,
    Bond(char),
    Ring(usize),
}

fn organic_token(symbol: &str) -> Option<AtomToken> {
    let (z, aromatic) = element(symbol)?;
    Some(AtomToken {
        smarts: format!("[{symbol}+0]"),
        atom: atom(Role::Core, z, aromatic, 0),
    })
}

fn lex(label: &str, kind: LabelKind) -> Option<Vec<Lexeme>> {
    let mut out = Vec::new();
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        let lexeme = match c {
            '[' => {
                let content: String = chars.by_ref().take_while(|&ch| ch != ']').collect();
                Lexeme::Atom(bracket_token(&content, kind)?)
            }
            'B' if chars.peek() == Some(&'r') => {
                chars.next();
                Lexeme::Atom(organic_token("Br")?)
            }
            'C' if chars.peek() == Some(&'l') => {
                chars.next();
                Lexeme::Atom(organic_token("Cl")?)
            }
            'B' | 'C' | 'N' | 'O' | 'P' | 'S' | 'F' | 'I' | 'c' | 'n' | 'o' | 's' | 'p' => {
                Lexeme::Atom(organic_token(c.encode_utf8(&mut [0; 4]))?)
            }
            '(' => Lexeme::Open,
            ')' => Lexeme::Close,
            '=' | '#' | '-' => Lexeme::Bond(c),
            '1'..='9' => Lexeme::Ring(c.to_digit(10).and_then(|d| usize::try_from(d).ok())?),
            _ => return None,
        };
        out.push(lexeme);
    }
    Some(out)
}

/// Label graph: SMARTS text, atoms, and bonds as `(atom, atom, symbol)`.
type LabelGraph = (String, Vec<PatternAtom>, Vec<(usize, usize, char)>);

fn build_graph(lexemes: Vec<Lexeme>) -> Option<LabelGraph> {
    let mut smarts = String::new();
    let mut atoms: Vec<PatternAtom> = Vec::new();
    let mut bonds = Vec::new();
    let mut previous: Option<usize> = None;
    let mut branches: Vec<Option<usize>> = Vec::new();
    let mut open_rings: BTreeMap<usize, (usize, char)> = BTreeMap::new();
    let mut pending = '-';
    for lexeme in lexemes {
        match lexeme {
            Lexeme::Atom(token) => {
                let index = atoms.len();
                if let Some(prev) = previous {
                    bonds.push((prev, index, pending));
                }
                pending = '-';
                smarts.push_str(&token.smarts);
                atoms.push(token.atom);
                previous = Some(index);
            }
            Lexeme::Open => {
                branches.push(previous);
                smarts.push('(');
            }
            Lexeme::Close => {
                previous = branches.pop()?;
                smarts.push(')');
            }
            Lexeme::Bond(symbol) => {
                pending = symbol;
                smarts.push(symbol);
            }
            Lexeme::Ring(digit) => {
                let here = previous?;
                if let Some((other, order)) = open_rings.remove(&digit) {
                    bonds.push((other, here, if pending == '-' { order } else { pending }));
                } else {
                    open_rings.insert(digit, (here, pending));
                }
                pending = '-';
                smarts.extend(char::from_digit(u32::try_from(digit).ok()?, 10));
            }
        }
    }
    (open_rings.is_empty() && branches.is_empty() && !atoms.is_empty())
        .then_some((smarts, atoms, bonds))
}

const fn is_core_carbon(atom: &PatternAtom) -> bool {
    atom.atomic_number == 6 && matches!(atom.role, Role::Core)
}

const fn is_core_chalcogen(atom: &PatternAtom) -> bool {
    matches!(atom.atomic_number, 8 | 16) && matches!(atom.role, Role::Core)
}

/// Compiles one label, or returns `None` if it uses syntax the tables do
/// not contain (so a corrupt table fails the library test, not silently).
pub(crate) fn compile_label(label: &str, kind: LabelKind) -> Option<CompiledPattern> {
    let (smarts, mut atoms, bonds) = build_graph(lex(label, kind)?)?;
    for &(a, b, order) in &bonds {
        let (first, second) = (*atoms.get(a)?, *atoms.get(b)?);
        let acyl = |carbon: &PatternAtom, partner: &PatternAtom| {
            order == '=' && is_core_carbon(carbon) && is_core_chalcogen(partner)
        };
        let (acyl_a, acyl_b) = (acyl(&first, &second), acyl(&second, &first));
        for (index, acyl_carbon) in [(a, acyl_a), (b, acyl_b)] {
            let entry = atoms.get_mut(index)?;
            entry.degree += 1;
            entry.acyl_carbon |= acyl_carbon;
        }
    }
    let query = parse_smarts(&smarts).ok()?;
    (query.atoms.len() == atoms.len()).then(|| CompiledPattern {
        label: label.to_string(),
        query,
        atoms,
    })
}
