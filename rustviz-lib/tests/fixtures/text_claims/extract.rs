//! Standalone pinned-nightly compiler driver. Tap the input to borrowck
//! before it is stolen. Join to the NLL files by rustc's exact dump key.
#![feature(rustc_private)]
extern crate rustc_ast;
extern crate rustc_driver;
extern crate rustc_hir;
extern crate rustc_interface;
extern crate rustc_middle;
extern crate rustc_mir_transform;
extern crate rustc_span;
#[path = "../../../../rustviz-plugin/src/text_oracle/operands.rs"]
mod extract;

// The standalone driver includes operands.rs without the plugin. Mirror
// its feature selection, including custom MIR argument recovery.
mod text_oracle {
    pub(crate) mod v2 {
        pub(crate) fn enabled() -> bool {
            std::env::var_os("RV3_TOOLTIP_V2").is_some_and(|v| v == "1")
        }
    }
}

struct Dump;
impl rustc_driver::Callbacks for Dump {
    fn config(&mut self, cfg: &mut rustc_interface::interface::Config) {
        cfg.override_queries = Some(|_, providers| {
            providers.queries.mir_promoted = |tcx, id| {
                let result = (rustc_interface::DEFAULT_QUERY_PROVIDERS.queries.mir_promoted)(tcx, id);
                let body = &*result.0.borrow();
                let key = tcx.def_path(id.to_def_id()).to_filename_friendly_no_crate();
                std::fs::write(format!("typed/{key}"), extract::operands(tcx, id, body)).unwrap();
                result
            };
        });
    }
}
fn main() {
    rustc_driver::run_compiler(&std::env::args().collect::<Vec<_>>(), &mut Dump);
}
