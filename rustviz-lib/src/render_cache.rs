//! The local backend's render cache and concurrency cap.
//!
//! **Cache.** A render of the local backend is a pure function of the
//! plugin binaries (`cargo-rv-plugin` and `rv-plugin-driver`), the toolchain
//! file, the scratch crate's manifest, the source, and the environment
//! variables the plugin or cargo read. When a cache directory is configured
//! (below), a successful render's stdout is stored under a SHA-256 of all of
//! those and served from there the next time, by any process: every test
//! binary of a `cargo test` and `scripts/probe-diff.sh` (which derives the
//! same key; keep [`key_material`] and its Python copy in step).
//! Failures are never cached.
//!
//! The cache is used only when a directory is configured: the
//! `RV_RENDER_CACHE_DIR` env var, or [`set_render_cache_dir`] (the test
//! binaries pass `<target>/tmp/rv-render-cache`). `RV_RENDER_CACHE=0`
//! turns it off whatever is configured. It is skipped for a render whose
//! environment asks the plugin to write files (`RUSTVIZ_DEBUG_LOG`, or
//! `RV3_FACTS` set to a path), and when the plugin binaries can't be found
//! the way cargo finds them.
//!
//! Layout: `<dir>/v1/<plugin build>/<k[..2]>/<k>`, where `<plugin build>` is
//! a hash of the two binaries; an entry is the stdout, zlib-compressed (a
//! render's JSON is 100 KB to 1 MB). Entries are written to a temp file and
//! renamed into place, so a reader sees a whole entry or none; one that
//! doesn't decompress to whole JSON is a miss. A plugin
//! build's directory unused for `RV_RENDER_CACHE_MAX_AGE_DAYS` (default 7)
//! is deleted when another build's is next used.
//!
//! **Cap.** At most `RV_RENDER_JOBS` (default: the number of cores) local
//! renders run at once per process. Test binaries render from nested
//! thread pools (libtest's threads, each running a `par_map` over all
//! cores), which without the cap ran several times more `cargo rv-plugin`s
//! than cores. With a cache directory, the renders of every process using
//! it are also capped together, by lock files in `<dir>/slots/`.

use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    env,
    ffi::OsString,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Condvar, Mutex, OnceLock},
    thread,
    time::{Duration, SystemTime},
};

/// Bumped when the key material or the entry format changes.
const VERSION: &str = "v1";

static CONFIGURED_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Use `dir` for the render cache of this process's local renders, unless
/// `RV_RENDER_CACHE_DIR` names another one or `RV_RENDER_CACHE=0`. Off by
/// default; the integration tests turn it on (see the module docs).
pub fn set_render_cache_dir(dir: impl Into<PathBuf>) {
    *CONFIGURED_DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir.into());
}

fn cache_dir() -> Option<PathBuf> {
    if env::var_os("RV_RENDER_CACHE").is_some_and(|v| v == "0") {
        return None;
    }
    match env::var_os("RV_RENDER_CACHE_DIR").filter(|d| !d.is_empty()) {
        Some(d) => Some(PathBuf::from(d)),
        None => CONFIGURED_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone(),
    }
}

/// Env vars that are set by the harnesses around a render and read by
/// neither the plugin nor cargo, so they stay out of the key (a test in
/// lib.rs checks that the plugin reads none of them). Every other variable
/// named `RV*` / `RUSTVIZ*` is in the key.
pub(crate) const NOT_IN_KEY: &[&str] = &[
    "RV_RENDER_CACHE",
    "RV_RENDER_CACHE_DIR",
    "RV_RENDER_CACHE_MAX_AGE_DAYS",
    "RV_RENDER_JOBS",
    "RV_RUNNER",
    "RV_RUNNER_IMAGE",
    "RV_RUNNER_SCRIPT",
    "RV_SANDBOX_CMD",
    "RV_WORKDIR",
    "RV_BIND",
    "RV_BOOK_JOBS",
    "RV_BOOK_ONLY",
    "RV_BOOK_DUMP",
    "RV_RENDER_BUDGET",
    "RV_ORACLE_CACHE",
    // scripts/probe-diff.sh
    "RV_REPO",
    "RV_WORK",
    "RV_OLD",
    "RV_NEW",
];

/// Cargo / rustc / rustup variables that can change what the plugin sees.
pub(crate) const BUILD_VARS: &[&str] = &[
    "RUSTUP_TOOLCHAIN",
    "RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "CARGO_BUILD_RUSTFLAGS",
    "CARGO_INCREMENTAL",
    "CARGO_BUILD_INCREMENTAL",
    "CARGO_PROFILE_DEV_INCREMENTAL",
    "RUSTC",
    "CARGO_BUILD_RUSTC",
    "RUSTC_WRAPPER",
    "CARGO_BUILD_RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER",
    "CARGO_BUILD_TARGET",
    "RUSTC_BOOTSTRAP",
    "CARGO_VERBOSE",
];

pub(crate) fn in_key(name: &str) -> bool {
    ((name.starts_with("RV") || name.starts_with("RUSTVIZ")) && !NOT_IN_KEY.contains(&name))
        || BUILD_VARS.contains(&name)
}

/// The environment asks the plugin for a side effect a cached render
/// would skip.
fn writes_files() -> bool {
    let set = |k: &str| env::var_os(k).filter(|v| !v.is_empty());
    set("RUSTVIZ_DEBUG_LOG").is_some() || set("RV3_FACTS").is_some_and(|v| v != "0" && v != "1")
}

/// `cargo-rv-plugin` as cargo finds a subcommand: `$CARGO_HOME/bin`
/// first, then `PATH`. The driver is the file rustc_plugin runs: its name
/// next to the canonical path of `cargo-rv-plugin`.
fn plugin_binaries() -> Option<[PathBuf; 2]> {
    let exe = format!("cargo-rv-plugin{}", env::consts::EXE_SUFFIX);
    let cargo_home = env::var_os("CARGO_HOME").filter(|h| !h.is_empty()).map(PathBuf::from).or_else(|| {
        env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(|h| PathBuf::from(h).join(".cargo"))
    });
    let mut dirs: Vec<PathBuf> = cargo_home.into_iter().map(|h| h.join("bin")).collect();
    if let Some(path) = env::var_os("PATH") {
        dirs.extend(env::split_paths(&path));
    }
    // (Relative entries are resolved against the scratch crate, not here.)
    if dirs.iter().any(|d| d.is_relative()) {
        return None;
    }
    let plugin = dirs.into_iter().map(|d| d.join(&exe)).find(|p| p.is_file())?;
    let driver = fs::canonicalize(&plugin)
        .ok()?
        .with_file_name(format!("rv-plugin-driver{}", env::consts::EXE_SUFFIX));
    driver.is_file().then_some([plugin, driver])
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// SHA-256 of a file's contents, remembered per (path, size, mtime) so a
/// binary replaced while the process runs is hashed again.
fn file_hash(path: &Path) -> Option<String> {
    type Memo = Mutex<HashMap<PathBuf, (u64, SystemTime, String)>>;
    static MEMO: OnceLock<Memo> = OnceLock::new();
    let meta = fs::metadata(path).ok()?;
    let stamp = (meta.len(), meta.modified().ok()?);
    let memo = MEMO.get_or_init(Default::default);
    if let Some((len, mtime, h)) = memo.lock().unwrap_or_else(|e| e.into_inner()).get(path) {
        if (*len, *mtime) == stamp {
            return Some(h.clone());
        }
    }
    let h = sha_hex(&fs::read(path).ok()?);
    memo.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_owned(), (stamp.0, stamp.1, h.clone()));
    Some(h)
}

/// The text whose hash is the key, and the plugin build's hash. One
/// `name value` line each; the env lines sorted by name, values lossily
/// decoded. scripts/probe-diff.sh builds the same text.
fn key_material(src: &str, manifest: &str, toolchain: &str) -> Option<(String, String)> {
    let [plugin, driver] = plugin_binaries()?;
    let build = sha_hex(format!("{}\n{}\n", file_hash(&plugin)?, file_hash(&driver)?).as_bytes());
    let key = key_text(&build, src, manifest, toolchain, env::vars_os());
    Some((key, build))
}

fn key_text(
    build: &str,
    src: &str,
    manifest: &str,
    toolchain: &str,
    vars: impl Iterator<Item = (OsString, OsString)>,
) -> String {
    let mut vars: Vec<(String, String)> = vars
        .filter_map(|(k, v): (OsString, OsString)| {
            let k = k.into_string().ok()?;
            in_key(&k).then(|| (k, v.to_string_lossy().into_owned()))
        })
        .collect();
    vars.sort();
    let mut m = format!(
        "rustviz-render-cache {VERSION}\nbuild {build}\ntoolchain {}\nmanifest {}\n",
        sha_hex(toolchain.as_bytes()),
        sha_hex(manifest.as_bytes())
    );
    for (k, v) in vars {
        m.push_str(&format!("env {k}={}\n", sha_hex(v.as_bytes())));
    }
    m.push_str(&format!("src {}\n", sha_hex(src.as_bytes())));
    m
}

/// Where a render of `src` is cached, if the cache is on for it.
pub(crate) struct Entry {
    path: PathBuf,
    material: String,
    src_manifest_toolchain: (String, String, String),
}

pub(crate) fn entry(src: &str, manifest: &str, toolchain: &str) -> Option<Entry> {
    let dir = cache_dir()?;
    if writes_files() {
        return None;
    }
    let (material, build) = key_material(src, manifest, toolchain)?;
    let k = sha_hex(material.as_bytes());
    let build_dir = dir.join(VERSION).join(&build);
    prune_once(&dir.join(VERSION), &build_dir);
    Some(Entry {
        path: build_dir.join(&k[..2]).join(&k),
        material,
        src_manifest_toolchain: (src.to_owned(), manifest.to_owned(), toolchain.to_owned()),
    })
}

impl Entry {
    /// The cached stdout; None if absent or not whole JSON (a write cut off
    /// by a crash), which is rendered again and overwritten.
    pub(crate) fn get(&self) -> Option<Vec<u8>> {
        let mut bytes = Vec::new();
        ZlibDecoder::new(File::open(&self.path).ok()?).read_to_end(&mut bytes).ok()?;
        serde_json::from_slice::<serde::de::IgnoredAny>(&bytes).ok()?;
        // Refresh the build directory's last use, for pruning.
        if let Some(stamp) = self.path.parent().and_then(Path::parent).map(|b| b.join("last-used")) {
            let _ = File::create(stamp);
        }
        Some(bytes)
    }

    /// Store a successful render. Not stored if the plugin binaries or the
    /// environment changed while it ran (the key would no longer describe
    /// what produced it).
    pub(crate) fn put(&self, stdout: &[u8]) {
        let (src, manifest, toolchain) = &self.src_manifest_toolchain;
        if key_material(src, manifest, toolchain).map(|(m, _)| m).as_deref() != Some(self.material.as_str()) {
            return;
        }
        self.store(stdout);
    }

    fn store(&self, stdout: &[u8]) {
        let Some(parent) = self.path.parent() else { return };
        if fs::create_dir_all(parent).is_err() {
            return;
        }
        let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let tmp = parent.join(format!(".tmp.{}.{nanos}.{:?}", std::process::id(), thread::current().id()));
        let written = File::create(&tmp).and_then(|f| {
            let mut z = ZlibEncoder::new(f, Compression::fast());
            z.write_all(stdout)?;
            z.finish().map(drop)
        });
        if written.is_err() || fs::rename(&tmp, &self.path).is_err() {
            let _ = fs::remove_file(&tmp);
        }
        if let Some(stamp) = parent.parent().map(|b| b.join("last-used")) {
            let _ = File::create(stamp);
        }
    }
}

/// Once per process and cache: delete the directories of plugin builds
/// other than `current` not used for `RV_RENDER_CACHE_MAX_AGE_DAYS`.
fn prune_once(root: &Path, current: &Path) {
    static DONE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    {
        let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
        if done.iter().any(|d| d == root) {
            return;
        }
        done.push(root.to_owned());
    }
    let days: u64 = env::var("RV_RENDER_CACHE_MAX_AGE_DAYS").ok().and_then(|d| d.parse().ok()).unwrap_or(7);
    let max_age = Duration::from_secs(days * 86_400);
    let Ok(builds) = fs::read_dir(root) else { return };
    for b in builds.flatten() {
        let path = b.path();
        if path == current || !path.is_dir() {
            continue;
        }
        let used = fs::metadata(path.join("last-used"))
            .or_else(|_| b.metadata())
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok());
        if used.is_some_and(|age| age > max_age) {
            let _ = fs::remove_dir_all(&path);
        }
    }
}

/// A license to run one render; see the module docs.
pub(crate) struct Slot {
    _file: Option<File>,
}

fn jobs() -> usize {
    static JOBS: OnceLock<usize> = OnceLock::new();
    *JOBS.get_or_init(|| {
        env::var("RV_RENDER_JOBS")
            .ok()
            .and_then(|j| j.parse().ok())
            .unwrap_or_else(|| thread::available_parallelism().map_or(2, |n| n.get()))
            .max(1)
    })
}

static RUNNING: Mutex<usize> = Mutex::new(0);
static FREED: Condvar = Condvar::new();

/// Waits until fewer than `jobs()` renders run in this process (and, with
/// a cache directory, in every process using it).
pub(crate) fn acquire() -> Slot {
    let n = jobs();
    let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    while *running >= n {
        running = FREED.wait(running).unwrap_or_else(|e| e.into_inner());
    }
    *running += 1;
    drop(running);
    Slot { _file: cache_dir().and_then(|d| lock_file_slot(&d.join("slots"), n)) }
}

impl Drop for Slot {
    fn drop(&mut self) {
        // The lock file (if any) unlocks when `_file` closes.
        *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        FREED.notify_one();
    }
}

/// One of `n` lock files in `dir`, waiting while all are held. None if
/// the directory can't be used (the in-process cap still applies).
fn lock_file_slot(dir: &Path, n: usize) -> Option<File> {
    fs::create_dir_all(dir).ok()?;
    let start = std::process::id() as usize;
    loop {
        for i in 0..n {
            let f = File::options().create(true).truncate(false).write(true).open(dir.join(format!("{}.lock", (start + i) % n))).ok()?;
            match f.try_lock() {
                Ok(()) => return Some(f),
                Err(fs::TryLockError::WouldBlock) => {}
                Err(fs::TryLockError::Error(_)) => return None,
            }
        }
        thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry_in(dir: &Path) -> Entry {
        Entry {
            path: dir.join("build").join("ab").join("abcd"),
            material: String::new(),
            src_manifest_toolchain: Default::default(),
        }
    }

    #[test]
    fn distinct_claim_envelopes_never_share_a_render() {
        let mut keys = std::collections::BTreeSet::new();
        for oracle in ["0", "1"] {
            for contract in ["0", "1"] {
                let vars = [("RV3_ORACLE", oracle), ("RV3_CONTRACT", contract)]
                    .into_iter()
                    .map(|(k, v)| (OsString::from(k), OsString::from(v)));
                let text = key_text("build", "src", "manifest", "toolchain", vars);
                assert!(keys.insert(sha_hex(text.as_bytes())));
            }
        }
    }

    #[test]
    fn a_cached_render_cannot_skip_the_other_incremental_mode() {
        let mut keys = std::collections::BTreeSet::new();
        for mode in [None, Some("0"), Some("1")] {
            let vars = mode.into_iter().map(|v| (OsString::from("CARGO_INCREMENTAL"), OsString::from(v)));
            assert!(keys.insert(key_text("build", "src", "manifest", "toolchain", vars)));
        }
    }

    #[test]
    fn an_entry_reads_back_what_was_stored() {
        let dir = tempfile::tempdir().unwrap();
        let e = entry_in(dir.path());
        assert!(e.get().is_none());
        let json = br#"{"code_panel":"<svg/>","timeline_panel":"<svg/>","height":1}"#;
        e.store(json);
        assert_eq!(e.get().as_deref(), Some(&json[..]));
        // Stored compressed.
        assert_ne!(fs::read(&e.path).unwrap(), json);
    }

    #[test]
    fn a_cut_off_or_foreign_entry_is_a_miss() {
        let dir = tempfile::tempdir().unwrap();
        let e = entry_in(dir.path());
        e.store(br#"{"code_panel":"<svg/>","timeline_panel":"<svg/>","height":1}"#);
        let whole = fs::read(&e.path).unwrap();
        fs::write(&e.path, &whole[..whole.len() / 2]).unwrap();
        assert!(e.get().is_none(), "half an entry");
        fs::write(&e.path, br#"{"code_panel":"#).unwrap();
        assert!(e.get().is_none(), "not zlib");
        let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
        z.write_all(br#"{"code_panel":"<sv"#).unwrap();
        fs::write(&e.path, z.finish().unwrap()).unwrap();
        assert!(e.get().is_none(), "zlib of cut-off JSON");
    }

    #[test]
    fn the_key_has_the_plugins_env_and_not_the_harness() {
        for k in ["RV3_CLAIMS_COMPUTED", "RV3_FACTS", "RV3_CONTRACT", "RV3_ORACLE", "RV_UNWIND_NOTES", "RUSTVIZ_DEBUG_LOG", "RUSTUP_TOOLCHAIN", "RUSTFLAGS"] {
            assert!(in_key(k), "{k}");
        }
        for k in ["RV_RENDER_CACHE_DIR", "RV_RUNNER", "RV_BOOK_JOBS", "PATH", "HOME", "CARGO_HOME", "TMPDIR"] {
            assert!(!in_key(k), "{k}");
        }
    }
}
