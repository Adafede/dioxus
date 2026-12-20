// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Rewrites `docs/benchmarks/parity.md` from the current goldens.

use std::process::ExitCode;

fn main() -> ExitCode {
    let root = bench::workspace_root();
    let run = || -> std::io::Result<()> {
        let (molecules, skipped) = bench::load_panel(&root)?;
        let report = bench::measure(
            &molecules,
            &skipped,
            &root.join("apps/smellfish-rs/public/np_model.bin"),
        )?;
        let floors = bench::Floors::parse(&std::fs::read_to_string(root.join("mk.local"))?);
        let page = bench::render_markdown(&report, &floors);
        std::fs::create_dir_all(root.join("docs/benchmarks"))?;
        std::fs::write(root.join("docs/benchmarks/parity.md"), page.as_bytes())?;
        for (name, rate) in report.rates() {
            println!(
                "{name}: {}/{} ({}‰)",
                rate.hits,
                rate.total,
                rate.permille()
            );
        }
        Ok(())
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("bench: {err}");
            ExitCode::FAILURE
        }
    }
}
