//! Compile the same review files as the command-line tests, allowing
//! a test to alter the evidence before giving it to the real gate.
use rustc_middle::ty::TyCtxt;

pub(super) fn with_compiler(source: &str, test: impl FnOnce(TyCtxt<'_>) + Send) {
    struct Probe<F>(Option<F>);
    impl<F: FnOnce(TyCtxt<'_>) + Send> rustc_driver::Callbacks for Probe<F> {
        fn config(&mut self, cfg: &mut rustc_interface::Config) {
            cfg.override_queries = Some(rustc_utils::mir::borrowck_facts::override_queries);
        }
        fn after_analysis<'tcx>(
            &mut self,
            _: &rustc_interface::interface::Compiler,
            tcx: TyCtxt<'tcx>,
        ) -> rustc_driver::Compilation {
            self.0.take().unwrap()(tcx);
            rustc_driver::Compilation::Stop
        }
    }

    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let root = std::process::Command::new(rustc)
        .args(["--print", "sysroot"])
        .output()
        .unwrap();
    assert!(root.status.success());
    let src = format!("{}/steps/{source}.rs", env!("CARGO_MANIFEST_DIR"));
    let args = [
        "rustc",
        &src,
        "--crate-type=lib",
        "--edition=2024",
        "-Zmir-opt-level=0",
        "-Zmaximal-hir-to-mir-coverage",
        "-Zidentify-regions",
        "--sysroot",
        std::str::from_utf8(&root.stdout).unwrap().trim(),
    ];
    let mut probe = Probe(Some(test));
    rustc_driver::run_compiler(&args.map(str::to_owned), &mut probe);
    assert!(probe.0.is_none());
}
