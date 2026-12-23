//! Helpers shared by the integration tests (`mod common;` in each).
#![allow(dead_code)] // (Each test uses a part of them.)

pub mod cells;
pub mod facts;
pub mod figures;
pub mod fixtures;
pub mod geometry;
pub mod invariants;
pub mod known;
pub mod lone_dots;
pub mod marks;
pub mod oracle;
pub mod svg;
pub mod well_formed;
pub mod workers;

/// Serve this binary's renders from the render cache shared by every test
/// binary, `<target>/tmp/rv-render-cache` (rustviz-lib's
/// `src/render_cache.rs`; `RV_RENDER_CACHE=0` turns it off).
pub fn use_render_cache() {
    rustviz_lib::set_render_cache_dir(std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("rv-render-cache"));
}
