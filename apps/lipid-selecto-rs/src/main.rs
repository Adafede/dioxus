// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Binary entry point for `lipid-selecto-rs`.
fn main() {
    if !upload::has_window() {
        return;
    }
    dioxus::launch(lipid_selecto_rs::app);
}
