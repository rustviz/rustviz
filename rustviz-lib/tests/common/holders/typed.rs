//! Additional rustc evidence for the sentence oracle. Stored under the
//! same source key and emitted by the same invocation as the .facts files.
use super::Loc;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    process::Command,
    sync::OnceLock,
};

pub const DRIVER: &str = include_str!("../../fixtures/text_claims/extract.rs");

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

#[derive(Debug, Default)]
pub struct Mir {
    pub id: Option<u32>,
    pub function: String,
    pub args: u32,
    pub names: BTreeMap<u32, String>,
    pub guards: BTreeSet<u32>,
    pub refs: BTreeSet<u32>,
    pub bools: BTreeSet<u32>,
    pub imaginary: BTreeMap<u32, u32>,
    pub steps: BTreeMap<Loc, Step>,
}

#[derive(Debug)]
pub struct Input {
    pub index: usize,
    pub mode: String,
    pub local: u32,
    pub path: String,
    pub ty: String,
}

#[derive(Debug, Default)]
pub struct Step {
    pub into_iter: Option<u32>,
    pub result_iter: bool,
    pub ignores_input: bool,
    pub operation: String,
    pub dest: Option<(u32, String, String)>,
    pub inputs: Vec<Input>,
    pub stmt: String,
    pub value: Option<u128>,
    pub range: Option<(u128, u128)>,
    pub literals: BTreeMap<usize, u128>,
    pub field_name: Option<String>,
    pub tested_place: Option<(u32, String)>,
    pub flag: String,
    pub fields: Vec<(u32, u32)>,
    pub written: Option<String>,
    pub projection: Option<(u32, String)>,
    pub may_unwind: bool,
    pub operands: Vec<(u32, String, String)>,
    pub defs: BTreeSet<u32>,
    pub uses: BTreeSet<u32>,
    pub span: (u32, u32),
    pub origin: (u32, u32),
    pub expansion: bool,
    pub switch_source: String,
}

impl Mir {
    pub fn ingest(&mut self, line: &str) {
        let mut f = line.split(' ');
        let tag = f.next().unwrap();
        let num = |s: &str| s.parse::<u32>().unwrap();
        let a = num(f.next().unwrap());
        if tag == "N" {
            self.names.insert(a, f.next().unwrap().to_owned());
            return;
        }
        let b = num(f.next().unwrap());
        let rest = |f: std::str::Split<'_, char>| f.collect::<Vec<_>>().join(" ");
        match tag {
            "H" => {
                self.id = Some(a);
                self.args = b;
                self.function = rest(f);
            }
            "T" => {
                if b != 0 {
                    self.refs.insert(a);
                }
                if f.next() == Some("1") {
                    self.bools.insert(a);
                }
                if f.next() == Some("1") { self.guards.insert(a); }
            }
            "I" => {
                self.imaginary.insert(a, b);
            }
            _ => {
                let s = self.steps.entry((a, b)).or_default();
                match tag {
                    "ITER" => {
                        s.into_iter = Some(num(f.next().unwrap()));
                        s.result_iter = f.next() == Some("1");
                    }
                    "O" => s.inputs.push(Input {
                        index: num(f.next().unwrap()) as usize,
                        mode: f.next().unwrap().into(),
                        local: num(f.next().unwrap()),
                        path: f.next().unwrap().into(),
                        ty: f.next().unwrap().into(),
                    }),
                    "G" => {
                        s.dest = Some((num(f.next().unwrap()), f.next().unwrap().into(), f.next().unwrap().into()));
                        s.operation = rest(f);
                    }
                    "A" => s.fields.push((num(f.next().unwrap()), num(f.next().unwrap()))),
                    "L" => s.written = Some(rest(f)),
                    "J" => s.projection = Some((num(f.next().unwrap()), rest(f))),
                    "INT" => { s.literals.insert(num(f.next().unwrap()) as usize, f.next().unwrap().parse().unwrap()); }
                    "FIELD" => s.field_name = Some(rest(f)),
                    "TEST" => s.tested_place = Some((num(f.next().unwrap()), rest(f))),
                    "RANGE" => s.range = Some((f.next().unwrap().parse().unwrap(), f.next().unwrap().parse().unwrap())),
                    "C" => s.value = f.next().unwrap().parse().ok(),
                    "M" => s.stmt = rest(f),
                    "P" => {
                        let l = num(f.next().unwrap());
                        let role = f.next().unwrap().to_owned();
                        s.operands.push((l, role, rest(f)));
                    }
                    "F" => s.flag = rest(f),
                    "W" => s.may_unwind = true,
                    "D" => {
                        s.defs.insert(num(f.next().unwrap()));
                    }
                    "U" => {
                        s.uses.insert(num(f.next().unwrap()));
                    }
                    "S" => {
                        let mut n = || num(f.next().unwrap());
                        s.span = (n(), n());
                        s.origin = (n(), n());
                        s.expansion = n() != 0;
                        s.switch_source = rest(f);
                    }
                    _ => unreachable!(),
                }
            }
        }
    }
}
