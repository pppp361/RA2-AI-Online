// Copyright (c) 2026 Halvor Nikolai Rusten and VERA20K contributors.
// SPDX-License-Identifier: GPL-3.0-only
// Additional GPLv3 Section 7 terms apply where applicable; see LEGAL.md.

//! Build script of `vera20k-app-leaf` (`src/app/leaf/Cargo.toml`): the test
//! group cfgs, the upstream mod compatibility version, the startup
//! splash's source location (`VERA20K_SOURCE`), and the sprite atlas's
//! `picture_budget` cfg.

#[path = "test_group_cfgs.rs"]
mod test_group_cfgs;

fn main() {
    println!("cargo::rerun-if-changed=../../app_leaf_build.rs");
    println!("cargo::rerun-if-changed=../../test_group_cfgs.rs");
    test_group_cfgs::emit();
    // mod.ini [Mod] Needs= checks the upstream engine version.
    println!("cargo::rustc-env=VERA20K_VERSION=0.4.9");
    println!("cargo::rustc-env=VERA20K_SOURCE=SOURCE.md");
    picture_budget();
}

/// Matches `build.rs` and `render_build.rs` for `picture_budget`.
fn picture_budget() {
    println!("cargo::rustc-check-cfg=cfg(picture_budget)");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").expect("Cargo sets target OS");
    let browser = std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32")
        && target_os == "unknown"
        && std::env::var_os("CARGO_FEATURE_WASM").is_some();
    if browser || target_os == "android" {
        println!("cargo::rustc-cfg=picture_budget");
    }
}
