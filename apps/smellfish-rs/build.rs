// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use std::error::Error;
use std::path::Path;

fn main() -> Result<(), Box<dyn Error>> {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")?;
    let manifest_dir = Path::new(&manifest_dir);

    for path in [
        "build.rs",
        "assets/smellfish.css",
        "assets/rdkit_bridge.js",
        "public/ertl_source_vs_synthetic.txt",
        "public/ertl_kingdom_enrichment.txt",
        "public/motif-library.js",
        "public/ertl_npsubstituents.txt",
        "public/lotus_1percent_scaffolds.txt",
        "public/np_model.bin",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }

    for required in [
        "public/ertl_source_vs_synthetic.txt",
        "public/ertl_kingdom_enrichment.txt",
        "public/ertl_npsubstituents.txt",
        "public/lotus_1percent_scaffolds.txt",
        "public/np_model.bin",
    ] {
        let full = manifest_dir.join(required);
        if !full.metadata().is_ok_and(|m| m.len() > 0) {
            return Err(format!("missing or empty checked-in asset: {}", full.display()).into());
        }
    }
    Ok(())
}
