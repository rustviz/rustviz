//! geo9b: the local backend's scratch project needs no default rustup
//! toolchain. `run_local` makes the project with `cargo new` in a tempdir;
//! when that tempdir is outside any checkout (no `rust-toolchain.toml`
//! above it) and rustup has no default toolchain (a `RUSTUP_HOME` that
//! holds only the pinned nightly, as on the shared build host), `cargo new`
//! failed and every render reported "cargo new failed". The library now
//! writes the pinned toolchain file into the scratch crate (and no longer
//! runs `cargo new`: it writes the same manifest itself), so the
//! `cargo rv-plugin` run in it needs no default toolchain either. The child
//! renders with `Rustviz::new_uncached`, so the render cache can't answer
//! for the plugin run.
//!
//! The parent test re-runs this binary's `render_in_scratch_tmpdir` with
//! `TMPDIR` set to a fresh directory outside the repository and
//! `RUSTUP_TOOLCHAIN` removed, so rustup's choice comes from the files it
//! finds. (On a machine whose rustup has a default toolchain the child
//! passes either way; the failure needs a rustup without one.)

use std::process::Command;

#[test]
fn local_render_needs_no_default_toolchain() {
    let scratch = std::env::temp_dir().join(format!("rv-toolchain-scaffold-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "render_in_scratch_tmpdir", "--ignored", "--nocapture"])
        .env("TMPDIR", &scratch)
        .env_remove("RUSTUP_TOOLCHAIN")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&scratch);
    assert!(out.status.success(), "render with TMPDIR outside the repo failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

#[test]
#[ignore = "run by local_render_needs_no_default_toolchain in a child process"]
fn render_in_scratch_tmpdir() {
    std::env::set_var("RV_RUNNER", "local");
    let rv = rustviz_lib::Rustviz::new_uncached("fn main() {\n    let s = String::from(\"a\");\n    let t = s;\n    println!(\"{}\", t);\n}\n");
    assert!(rv.is_ok(), "{}", rv.err().map(|e| e.to_string()).unwrap_or_default());
}
