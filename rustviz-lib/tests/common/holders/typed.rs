//! Additional rustc evidence for the sentence oracle. Stored under the
//! same source key and emitted by the same invocation as the .facts files.
use super::Loc;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    process::Command,
    sync::OnceLock,
};

pub const DRIVER: &str = concat!(include_str!("../../fixtures/text_claims/extract.rs"), include_str!("../../../../rustviz-plugin/src/text_oracle/operands.rs"), include_str!("../../../../rustviz-plugin/src/text_oracle/alias.rs"), include_str!("../../../../rustviz-plugin/src/text_oracle/identity.rs"));

pub fn compiler(tc: &str) -> Result<Command, String> {
    static BIN: OnceLock<Result<(PathBuf, PathBuf), String>> = OnceLock::new();
    let (bin, root) = BIN
        .get_or_init(|| {
            let run = |cmd: &mut Command| {
                let result = cmd.env("RUSTUP_TOOLCHAIN", tc).output().map_err(|e| e.to_string())?;
                if !result.status.success() {
                    return Err(String::from_utf8_lossy(&result.stderr).into_owned());
                }
                Ok(String::from_utf8_lossy(&result.stdout).trim().to_owned())
            };
            let root = PathBuf::from(run(Command::new("rustc").args(["--print", "sysroot"]))?);
            let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let bin = dir.join(format!(
                "text-rustc-{}{}",
                std::process::id(),
                std::env::consts::EXE_SUFFIX
            ));
            run(Command::new("rustc")
                .args(["--edition=2024", "-L"])
                .arg(root.join("lib"))
                .arg(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/fixtures/text_claims/extract.rs"
                ))
                .arg("-o")
                .arg(&bin))?;
            Ok((bin, root))
        })
        .as_ref()
        .map_err(Clone::clone)?;
    let mut cmd = Command::new(bin);
    cmd.arg("--sysroot")
        .arg(root)
        .env("LD_LIBRARY_PATH", root.join("lib"))
        .env("DYLD_LIBRARY_PATH", root.join("lib"));
    Ok(cmd)
}

include!("../../../../rustviz-plugin/src/text_oracle/typed.rs");
