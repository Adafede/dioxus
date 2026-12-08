// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! SPARQL query builders for `WDQS` and `QLever` endpoints over `InChIKey` batches.

use std::collections::HashSet;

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

/// Builds the Wikidata LOTUS query for the selected SPARQL endpoint dialect.
#[must_use]
pub(crate) fn build_lotus_query(inchikeys: &[String], dialect: LotusDialect) -> String {
    let values = format_sparql_values(inchikeys);
    if values.is_empty() {
        return "SELECT DISTINCT ?inchikey ?related_item ?source_taxon WHERE {} # empty"
            .to_string();
    }
    let (extra_prefixes, inner_vars, inner_body, matched_bind) = match dialect {
        LotusDialect::Wdqs => {
            let exact_branch = format!(
                r#"        VALUES ?inchikey {{ {values} }}
        BIND(SUBSTR(?inchikey, 1, 14) AS ?connectivity)
        ?item wdt:P235 ?inchikey .
        ?item (wdt:P3364|wdt:P6185|(wdt:P279*)|^(wdt:P279+)) ?related_item .
        OPTIONAL {{ ?related_item wdt:P235 ?related_inchikey . }}
        OPTIONAL {{
          ?item wdt:P6185 ?related_item .
          BIND("true"^^xsd:boolean AS ?is_tautomer)
        }}
        FILTER(((?item = ?related_item) || (BOUND(?is_tautomer))) || (STRSTARTS(?related_inchikey, ?connectivity)))"#
            );
            (
                "PREFIX xsd: <http://www.w3.org/2001/XMLSchema#>\n",
                "?inchikey ?connectivity ?related_item ?matched_inchikey",
                exact_branch,
                "        BIND(?related_inchikey AS ?matched_inchikey)",
            )
        }
        LotusDialect::Qlever => {
            let mut body = format!(
                r"      {{
        VALUES ?inchikey {{ {values} }}
        ?item wdt:P235 ?inchikey .
        ?item wdt:P6185 ?related_item .
        OPTIONAL {{ ?related_item wdt:P235 ?related_inchikey . }}
      }}"
            );
            for (prefix, rep) in unique_connectivity_prefixes(inchikeys) {
                body.push_str(
                    "\n      UNION\n      {\n        # Native QLever compressed dictionary literal prefix lookup\n        ?related_item wdt:P235 ?prefix_inchikey .\n        FILTER(STRSTARTS(?prefix_inchikey, \"",
                );
                write_escaped_sparql_literal(&mut body, &prefix);
                body.push_str("\"))\n        BIND(\"");
                write_escaped_sparql_literal(&mut body, rep);
                body.push_str("\" AS ?inchikey)\n      }");
            }
            (
                "",
                "?inchikey ?related_item ?matched_inchikey",
                body,
                "      BIND(COALESCE(?related_inchikey, ?prefix_inchikey) AS ?matched_inchikey)",
            )
        }
    };
    format!(
        r"PREFIX wdt: <http://www.wikidata.org/prop/direct/>
{extra_prefixes}SELECT DISTINCT ?inchikey ?related_item ?source_taxon ?matched_inchikey WHERE {{
  {{
    SELECT DISTINCT {inner_vars} WHERE {{
{inner_body}
{matched_bind}
    }}
  }}
  OPTIONAL {{ ?related_item (wdt:P703/wdt:P225) ?source_taxon . }}
}}"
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
