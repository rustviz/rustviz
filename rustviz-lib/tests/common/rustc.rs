//! Compile a single complete example with rustc in edition 2024.
//! Never run it. An incomplete compiler run gives no verdict.
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;

fn toolchain() -> String {
    let t = include_str!("../../../rust-toolchain.toml");
    t.lines()
        .find_map(|l| {
            l.trim().strip_prefix("channel").map(|r| {
                r.trim_start_matches([' ', '='])
                    .trim()
                    .trim_matches('"')
                    .to_owned()
            })
        })
        .expect("channel in rust-toolchain.toml")
}

fn cache_dir() -> PathBuf {
    std::env::var_os("RV_ORACLE_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_TARGET_TMPDIR")).join("rv-oracle-cache"))
}

/// One error: (code, primary line, message, lines of the spans that say
/// where a borrow is "later used" / "might be used").
type Diag = (Option<String>, Option<u32>, String, Vec<u32>);

/// `rustc -vV` of the pinned toolchain (version, commit, host): part of
/// every cache key.
fn rustc_version() -> &'static str {
    static V: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    V.get_or_init(|| {
        Command::new("rustc")
            .arg("-vV")
            .env("RUSTUP_TOOLCHAIN", toolchain())
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    })
}

/// Cache a completed check, including a successful empty list.
pub(crate) fn diagnostics(src: &str) -> Result<Vec<serde_json::Value>, String> {
    let tc = toolchain();
    let mut h = DefaultHasher::new();
    ("rv-oracle-5-entry", tc.as_str(), rustc_version(), src).hash(&mut h);
    let key = format!("{:016x}{:08x}", h.finish(), src.len());
    let dir = cache_dir();
    let cached = dir.join(format!("{}.json", key));
    if let Some(d) = std::fs::read_to_string(&cached)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<serde_json::Value>>(&s).ok())
    {
        return Ok(d);
    }
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let file = tmp.path().join("probe.rs");
    std::fs::write(&file, src).map_err(|e| e.to_string())?;
    // Independent of the driver's name-resolution callback. Only
    // E0601 (missing main) can select the library run. In particular
    // E0580 and E0277 must survive as errors in an executable.
    let mut diags = check(&tc, &file, tmp.path(), "bin")?;
    if diags.iter().any(|v| v["code"]["code"] == "E0601") {
        diags = check(&tc, &file, tmp.path(), "lib")?;
    }
    let _ = std::fs::create_dir_all(&dir);
    let part = dir.join(format!(
        "{}.{}.{:?}.tmp",
        key,
        std::process::id(),
        std::thread::current().id()
    ));
    if serde_json::to_string(&diags).is_ok_and(|j| std::fs::write(&part, j).is_ok()) {
        let _ = std::fs::rename(&part, &cached);
    }
    Ok(diags)
}

fn check(tc: &str, file: &Path, dir: &Path, kind: &str) -> Result<Vec<serde_json::Value>, String> {
    let out = Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "--crate-type",
            kind,
            "--emit=metadata",
            "--error-format=json",
            "-A",
            "warnings",
            "--crate-name",
            "rv_oracle_probe",
            "--out-dir",
        ])
        .arg(dir)
        .arg(file)
        .env("RUSTUP_TOOLCHAIN", tc)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .map_err(|e| format!("run rustc: {}", e))?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    // A finished compile with errors exits 1 and says "aborting due to";
    // anything else (killed, crashed) gives no verdict.
    if !out.status.success()
        && (out.status.code() != Some(1) || !stderr.contains("aborting due to"))
    {
        return Err(format!(
            "rustc didn't finish: {:?} {}",
            out.status,
            stderr.chars().take(400).collect::<String>()
        ));
    }
    if !out.status.success() && !stderr.contains("\"level\":\"error\"") {
        return Err(format!(
            "rustc failed without a diagnostic: {}",
            stderr.chars().take(400).collect::<String>()
        ));
    }
    let mut diags = Vec::new();
    for l in stderr.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(l) else {
            continue;
        };
        if v["level"] != "error" {
            continue;
        }
        if v["code"].is_null() && v["spans"].as_array().is_none_or(Vec::is_empty) {
            continue; // summary, without any source diagnosis
        }
        // Some errors point back to an earlier move or write and
        // identify the inserted use only in a secondary span. Keep
        // all offsets, labels and expansion chains for the page test.
        diags.push(v);
    }
    if diags.iter().any(|v| v["code"]["code"] == "E0463") {
        return Err("rustc can't find a crate (E0463): toolchain setup".to_owned());
    }
    if !out.status.success() && diags.is_empty() {
        return Err(format!(
            "rustc failed: {}",
            stderr.chars().take(400).collect::<String>()
        ));
    }
    Ok(diags)
}

// The older oracle uses only a projection of the full diagnostics.
pub(crate) fn rustc_errors(src: &str) -> Result<Vec<Diag>, String> {
    let mut diags = vec![];
    for v in diagnostics(src)? {
        let code = v["code"]["code"].as_str().map(str::to_owned);
        let line = v["spans"].as_array().and_then(|ss| {
            ss.iter()
                .find(|s| s["is_primary"] == true)
                .and_then(|s| s["line_start"].as_u64())
                .map(|l| l as u32)
        });
        let mut msg = v["message"].as_str().unwrap_or("").to_owned();
        // A move out of a Box's contents (`let s = *b;`) is reported as "moved
        // value: `b`", but the note says "move occurs because `*b` ..." and the
        // Box allocation is still owned: the state is "partly moved".
        if v["children"].as_array().into_iter().flatten().any(|c| {
            c["message"]
                .as_str()
                .is_some_and(|m| m.starts_with("move occurs because `*"))
        }) {
            msg.push_str(" [moves out of a deref]");
        }
        if line.is_none() && code.is_none() {
            continue; // "aborting due to N previous errors"
        }
        let later: Vec<u32> = v["spans"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| {
                s["label"]
                    .as_str()
                    .is_some_and(|l| l.contains("later used") || l.contains("might be used"))
            })
            .filter_map(|s| s["line_start"].as_u64().map(|l| l as u32))
            .collect();
        diags.push((code, line, msg, later));
    }
    Ok(diags)
}
