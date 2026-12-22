//! Helpers shared by the integration tests (`mod common;` in each).
#![allow(dead_code)]

pub mod cells;
pub mod contract;
pub mod figures;
pub mod fixtures;
pub mod geometry;
pub mod holders;
pub mod invariants;
pub mod known;
pub mod lone_dots;
pub mod marks;
pub mod oracle;
pub mod svg;
pub mod well_formed;
pub mod workers;

/// For a test binary whose expectations are V1 wording: its renders ask for
/// V1 text. V2 is what users get (`tooltip_v2.rs`, `default_text.rs`), and
/// these expectations are never re-pinned to it. Call it before the first
/// render; every plugin run inherits this process's environment.
pub fn use_v1_text() {
    std::env::set_var("RV3_TOOLTIP_V2", "0");
}

/// Serve this binary's renders from the render cache shared by every test
/// binary, `<target>/tmp/rv-render-cache` (rustviz-lib's
/// `src/render_cache.rs`; `RV_RENDER_CACHE=0` turns it off).
pub fn use_render_cache() {
    rustviz_lib::set_render_cache_dir(std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("rv-render-cache"));
}
