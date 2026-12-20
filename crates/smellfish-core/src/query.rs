// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! SPARQL query builders for `WDQS` and `QLever` endpoints over `InChIKey` batches.

use std::collections::HashSet;
use std::fmt::Write as _;

/// SPARQL dialect target for LOTUS compound queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LotusDialect {
    /// Wikidata Query Service endpoint.
    Wdqs,
    /// Compressed-dictionary `QLever` Wikidata endpoint.
    Qlever,
}

fn unique_connectivity_prefixes(inchikeys: &[String]) -> Vec<(String, &str)> {
    let mut seen = HashSet::new();
    let mut prefixes = Vec::new();
    for ik in inchikeys.iter().filter(|s| !s.is_empty()) {
        let prefix: String = ik.chars().take(14).collect();
        if seen.insert(prefix.clone()) {
            prefixes.push((prefix, ik.as_str()));
        }
    }
    prefixes
}

/// Prefixes used by [`build_lotus_query`].
const LOTUS_PREFIXES: &str = "PREFIX wdt: <http://www.wikidata.org/prop/direct/>
PREFIX p: <http://www.wikidata.org/prop/>
PREFIX ps: <http://www.wikidata.org/prop/statement/>
PREFIX pr: <http://www.wikidata.org/prop/reference/>
PREFIX prov: <http://www.w3.org/ns/prov#>
PREFIX wikibase: <http://wikiba.se/ontology#>
";

/// A LOTUS occurrence, as the pinned `lotus-search` defines it: a
/// `found in taxon` (`P703`) statement that is not deprecated and cites a
/// source through `prov:wasDerivedFrom/pr:P248`. An unreferenced `P703`
/// statement names no taxon here, so the compound counts as a Wikidata
/// record without LOTUS evidence.
const LOTUS_OCCURRENCE: &str = "  OPTIONAL {
    ?related_item p:P703 ?occurrence .
    ?occurrence ps:P703 ?taxon ;
                wikibase:rank ?rank ;
                prov:wasDerivedFrom ?reference .
    FILTER(?rank != wikibase:DeprecatedRank)
    ?reference pr:P248 ?source .
    ?taxon wdt:P225 ?source_taxon .
  }
";

/// Builds the Wikidata LOTUS query for the selected SPARQL endpoint dialect.
///
/// Both dialects ask the same question: which Wikidata compounds share the
/// queried `InChIKey`, are its tautomers, or share its 14-character
/// connectivity block, and in which taxa does LOTUS record them. Only the
/// way same-connectivity compounds are found differs:
///
/// - `QLever` scans the `InChIKey` dictionary by literal prefix, which its
///   compressed dictionary answers directly.
/// - WDQS cannot scan all `InChIKey`s, so it walks the stereoisomer
///   (`P3364`) and subclass (`P279`) links from the exact compound and keeps
///   those with the same connectivity block.
#[must_use]
pub(crate) fn build_lotus_query(inchikeys: &[String], dialect: LotusDialect) -> String {
    let values = format_sparql_values(inchikeys);
    if values.is_empty() {
        return "SELECT DISTINCT ?inchikey ?related_item ?source_taxon WHERE {} # empty"
            .to_string();
    }
    let mut body = format!(
        "      {{
        VALUES ?inchikey {{ {values} }}
        ?item wdt:P235 ?inchikey .
        ?item wdt:P6185? ?related_item .
        OPTIONAL {{ ?related_item wdt:P235 ?matched_inchikey . }}
      }}"
    );
    match dialect {
        LotusDialect::Qlever => {
            for (prefix, representative) in unique_connectivity_prefixes(inchikeys) {
                body.push_str(
                    "\n      UNION\n      {\n        ?related_item wdt:P235 ?matched_inchikey .\n        FILTER(STRSTARTS(?matched_inchikey, \"",
                );
                write_escaped_sparql_literal(&mut body, &prefix);
                body.push_str("\"))\n        BIND(\"");
                write_escaped_sparql_literal(&mut body, representative);
                body.push_str("\" AS ?inchikey)\n      }");
            }
        }
        LotusDialect::Wdqs => {
            let _ = write!(
                body,
                "
      UNION
      {{
        VALUES ?inchikey {{ {values} }}
        ?item wdt:P235 ?inchikey .
        ?item (wdt:P3364|^wdt:P3364|wdt:P279+|^wdt:P279+) ?related_item .
        ?related_item wdt:P235 ?matched_inchikey .
        FILTER(STRSTARTS(?matched_inchikey, SUBSTR(?inchikey, 1, 14)))
      }}"
            );
        }
    }
    format!(
        "{LOTUS_PREFIXES}SELECT DISTINCT ?inchikey ?related_item ?source_taxon ?matched_inchikey WHERE {{
  {{
    SELECT DISTINCT ?inchikey ?related_item ?matched_inchikey WHERE {{
{body}
    }}
  }}
{LOTUS_OCCURRENCE}}}"
    )
}

/// Builds the `PubChem` `QLever` query for a chunk of `InChIKey` values (exact CID + stereoisomers).
#[must_use]
pub(crate) fn build_pubchem_sparql(chunk: &[String]) -> String {
    let values = format_sparql_values(chunk);
    if values.is_empty() {
        return "SELECT DISTINCT ?inchikey ?related_cid WHERE {} # empty".to_string();
    }
    format!(
        r"
PREFIX cheminf: <http://semanticscience.org/resource/>
PREFIX dcterms: <http://purl.org/dc/terms/>
PREFIX vocab: <http://rdf.ncbi.nlm.nih.gov/pubchem/vocabulary#>

SELECT DISTINCT ?inchikey ?related_cid WHERE {{
  VALUES ?inchikey {{ {values} }}
  ?compound vocab:inchikey ?inchikey .
  {{
    ?compound dcterms:identifier ?related_cid .
  }}
  UNION
  {{
    ?compound cheminf:CHEMINF_000461 ?stereoisomer .
    ?stereoisomer dcterms:identifier ?related_cid .
  }}
}}
"
    )
}

fn format_sparql_values(inchikeys: &[String]) -> String {
    let mut out = String::with_capacity(inchikeys.len() * 30);
    for value in inchikeys.iter().filter(|s| !s.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push('"');
        write_escaped_sparql_literal(&mut out, value);
        out.push('"');
    }
    out
}

fn write_escaped_sparql_literal(out: &mut String, value: &str) {
    for c in value.chars() {
        match c {
            '\\' => out.push_str(r"\\"),
            '"' => out.push_str(r#"\""#),
            '\n' => out.push_str(r"\n"),
            '\r' => out.push_str(r"\r"),
            '\t' => out.push_str(r"\t"),
            c if c.is_control() => {}
            other => out.push(other),
        }
    }
}

/// Escapes backslashes, quotes, and ASCII control whitespace for a SPARQL string literal.
#[cfg(test)]
#[must_use]
pub(crate) fn escape_sparql_literal(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    write_escaped_sparql_literal(&mut out, value);
    out
}
