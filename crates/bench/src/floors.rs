// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! `SCIENCE_FLOOR_*` ratchet values read from `mk.local`.

use std::collections::BTreeMap;

const PREFIX: &str = "SCIENCE_FLOOR_";
const SUFFIX: &str = "_PERMILLE";

/// Per mille floors keyed by metric name (`SCIENCE_FLOOR_<NAME>_PERMILLE`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Floors(BTreeMap<String, u32>);

impl Floors {
    /// Parses every `SCIENCE_FLOOR_<NAME>_PERMILLE="<n>"` line of `text`.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut out = BTreeMap::new();
        for line in text.lines() {
            let Some((key, value)) = line.trim().split_once('=') else {
                continue;
            };
            let Some(name) = key
                .strip_prefix(PREFIX)
                .and_then(|rest| rest.strip_suffix(SUFFIX))
            else {
                continue;
            };
            let value = value
                .split('#')
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches('"');
            if let Ok(n) = value.parse() {
                out.insert(name.to_string(), n);
            }
        }
        Self(out)
    }

    /// Floor for `name`, if declared.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<u32> {
        self.0.get(name).copied()
    }

    /// Iterates over `(name, floor)` pairs in name order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, u32)> {
        self.0.iter().map(|(k, v)| (k.as_str(), *v))
    }
}
