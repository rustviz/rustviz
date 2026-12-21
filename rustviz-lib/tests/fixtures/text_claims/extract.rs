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

// Match RustViz's analysis target (D70), including when this
// standalone, metadata-only compiler runs on a pthread host. A host
// lock's private allocation adds Drop terminators and shifts later
// MIR locations, even for unrelated bindings. Classify only std's
// private platform implementation. Mutex<T> itself and its payload
// still take the ordinary compiler path.
fn platform_lock(tcx: rustc_middle::ty::TyCtxt<'_>, id: rustc_hir::def_id::DefId) -> bool {
    if id.is_local() || tcx.crate_name(id.krate).as_str() != "std" {
        return false;
    }
    let path = tcx.def_path(id);
    let mut modules = path.data.iter().filter_map(|part| part.data.get_opt_name());
    matches!((modules.next(), modules.next()), (Some(a), Some(b))
        if a.as_str() == "sys" && b.as_str() == "sync")
}

struct Dump;
impl rustc_driver::Callbacks for Dump {
    fn config(&mut self, cfg: &mut rustc_interface::interface::Config) {
        cfg.override_queries = Some(|_, providers| {
            providers.queries.adt_drop_tys = |tcx, id| {
                if platform_lock(tcx, id) {
                    return Ok(rustc_middle::ty::List::empty());
                }
                (rustc_interface::DEFAULT_QUERY_PROVIDERS.queries.adt_drop_tys)(tcx, id)
            };
            providers.queries.adt_significant_drop_tys = |tcx, id| {
                if platform_lock(tcx, id) {
                    return Ok(rustc_middle::ty::List::empty());
                }
                (rustc_interface::DEFAULT_QUERY_PROVIDERS.queries.adt_significant_drop_tys)(tcx, id)
            };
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
