//! A figure whose V2 text couldn't be written is drawn without tooltips; the
//! CLI must say so. (`a_failed_emit_is_a_visible_warning` in rustviz-plugin
//! checks that the plugin reports it.)
#![cfg(unix)]
use std::{env, fs, path::Path, process::Command};

#[test]
fn the_cli_prints_the_warning() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("failed_emit");
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("moved.rs");
    fs::write(&input, "// emit fails\nfn main() {}\n").unwrap();
    let fake = concat!(env!("CARGO_MANIFEST_DIR"), "/../rustviz-lib/tests/fixtures/failed_emit");
    for command in ["svg", "html"] {
        let out = Command::new(env!("CARGO_BIN_EXE_rustviz"))
            .arg(command)
            .arg(&input)
            .env("PATH", format!("{fake}:{}", env::var("PATH").unwrap()))
            .env("RV_RUNNER", "local")
            .env("RV_RENDER_CACHE", "0")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{stderr}");
        assert!(stderr.contains(&format!("warning: {}: RustViz couldn't check the explanations <here>", input.display())), "{command}: {stderr}");
    }
}
