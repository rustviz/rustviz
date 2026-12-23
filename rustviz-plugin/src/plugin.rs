use crate::row_space::RowOf;
use std::collections::{HashMap, BTreeMap, HashSet};
use simplelog::*;
use std::fs::OpenOptions;
use log::error;
use rustc_hir::ItemKind;
use rustc_middle::ty::TyCtxt;
use crate::portable;
use crate::RVPluginArgs;
use crate::utils::{RV1Helper, annotate_enum_variant, annotate_toplevel_fn, annotate_struct_field};
use crate::svg_generator::data::ApproxNote;

/// True for top-level items the user did not write: anything whose
/// span comes from a macro expansion, e.g. the `impl Debug for T`
/// that `#[derive(Debug)]` generates. A hand-written impl (even of
/// the same trait) has a plain source span and is still visited.
fn is_generated_item(item: &rustc_hir::Item<'_>) -> bool {
  item.span.from_expansion()
}

/// The local path of the file `span` is in, if it's a real file.
fn file_path_of(tcx: TyCtxt, span: rustc_span::Span) -> Option<std::path::PathBuf> {
  match tcx.sess.source_map().span_to_filename(span) {
    rustc_span::FileName::Real(f) => f.local_path().map(|p| p.to_path_buf()),
    _ => None,
  }
}

/// The path rustc uses for the crate source file `wanted` (relative to
/// the crate directory), or `None` if the crate doesn't compile it.
fn find_compiled_file(tcx: TyCtxt, wanted: &str) -> Option<std::path::PathBuf> {
  let want = std::fs::canonicalize(wanted).ok()?;
  tcx.sess.source_map().files().iter().find_map(|f| match &f.name {
    rustc_span::FileName::Real(r) => {
      let p = r.local_path()?;
      (std::fs::canonicalize(p).ok()? == want).then(|| p.to_path_buf())
    }
    _ => None,
  })
}

// "The main function"
pub fn rv_visitor(tcx: TyCtxt, args: &RVPluginArgs) {
  let Some((mut testing_helper, rv)) = crate::leaving_out_failures(tcx, || render_crate(tcx, args)) else { return };
  if let Err(e) = testing_helper.emit_vis(&rv, args.write_to_cwd) {
    eprintln!("{}", e);
  }
}

/// Pure crate rendering into a `Rustviz` value using an explicit `RenderCtx`,
/// without touching any process-global rendering state.
pub(crate) fn render_crate(
    tcx: TyCtxt,
    args: &RVPluginArgs,
) -> Option<(RV1Helper, crate::rustviz_library::rv::Rustviz)> {
  let mut ctx = crate::svg_generator::svg_frontend::RenderCtx::new();

  // The visitor's `info!` trace goes to a file only when asked for:
  // `RUSTVIZ_DEBUG_LOG=1` writes `output.log` in the current directory,
  // and any other non-empty value is the path to write. (It used to be
  // created, and truncated, in the cwd on every run.)
  if let Some(want) = std::env::var_os("RUSTVIZ_DEBUG_LOG").filter(|v| !v.is_empty()) {
    let path = if want == "1" { std::ffi::OsString::from("output.log") } else { want };
    let log_file = match OpenOptions::new()
      .create(true)
      .write(true)
      .truncate(true)
      .open(&path)
    {
      Ok(file) => file,
      Err(e) => {
          eprintln!("Error opening log file {:?}: {:?}", path, e);
          return None;
      }
    };
    CombinedLogger::init(
      vec![
          WriteLogger::new(
              LevelFilter::Info,
              Config::default(),
              log_file,
          )
      ]
    ).ok(); // (Already there when a render starts over.)
  }

  // Data structures to be passed to visitor
  let mut testing_helper: RV1Helper = RV1Helper::new();
  // The file to visualize: `--file`, or else the crate root rustc is
  // compiling (`src/lib.rs` or `src/main.rs`).
  let root_file = match &args.file {
    None => file_path_of(tcx, tcx.def_span(rustc_hir::def_id::CRATE_DEF_ID)),
    Some(wanted) => match find_compiled_file(tcx, wanted) {
      Some(p) => Some(p),
      None => {
        eprintln!("{wanted} isn't compiled as part of this crate (check its `mod` declaration)");
        std::process::exit(1);
      }
    },
  };
  let target_file = root_file.as_ref().and_then(|p| std::fs::canonicalize(p).ok());
  // True when `span` lies in the file being visualized; items from
  // other files of the crate (`mod` files) are skipped, since their
  // line numbers index a different file.
  let in_target = |span: rustc_span::Span| -> bool {
    match &target_file {
      Some(t) => file_path_of(tcx, span)
        .and_then(|p| std::fs::canonicalize(p).ok())
        .is_some_and(|p| &p == t),
      None => true,
    }
  };
  let a_map: BTreeMap<usize, String> = match testing_helper.initialize_line_map(root_file) {
    Ok(l) => l,
    Err(e) => {
      error!("{}", e);
      eprintln!("RustViz couldn't read the crate's source file ({e}). RustViz visualizes a single-file crate: src/lib.rs or src/main.rs.");
      std::process::exit(1);
    }
  };
  // Lines carrying a `// rustviz: skip` or `// rustviz: hide`
  // marker. Both kinds bypass body traversal here and visit_local
  // suppression in the per-fn visitor; the `hide` subset is also
  // consulted below to compute `hidden_source_lines`, which the
  // renderer uses to drop the entire fn from the displayed source.
  let skip_lines: HashSet<usize> = testing_helper.skip_lines.clone();
  let hide_marker_lines: HashSet<usize> = testing_helper.hide_lines.clone();
  // Filled below with every source line that belongs to a `hide`-
  // marked fn (signature through closing brace, plus the immediately
  // preceding blank line if any — keeps the surrounding spacing
  // tidy when fns at the end of the file are removed).
  let mut hidden_source_lines: HashSet<usize> = HashSet::new();
  let mut approx_notes: Vec<ApproxNote> = Vec::new();
  // The marks of the trial's lines (`RV3_GRAPH_LINES`).
  let mut graph_marks = crate::facts::marks::Marks::default();
  // #135: the async fns and blocks whose omitted body a note explains.
  let mut async_explained: HashSet<rustc_hir::def_id::DefId> = HashSet::new();
  let mut a_line_map = crate::annotated_source_gen::words::CodeLines::new(&a_map);
  let mut owner_to_hash: HashMap<String, usize> = HashMap::new();
  let mut drawing_columns = crate::body_columns::DrawingColumns::default();
  let mut rap_hash_num: usize = 1;
  // RustViz 3 fact layer: feeds the state table, single-source renderer, and
  // (when `RV3_FACTS` asks for them) the JSON dump.
  crate::rustc_events::dump(tcx, &in_target);
  let mut crate_facts = crate::facts::collect_crate(tcx, &in_target, &ctx.bindings);
  // A body the fact layer failed on would be drawn without its facts (or
  // not at all): fail the render instead, naming it.
  if let Some(failure) = crate_facts.errors.first() {
    failure.clone().fail();
  }
  let state_table = crate::facts::table::StateTable::from_facts(&crate_facts);
  // MIR locations and loan ids are local to the exact body.
  let body_facts = |def_id: rustc_hir::def_id::LocalDefId| {
    crate_facts.bodies.iter().find(|b| b.def_id == def_id.to_def_id())
  };
  // Every body's model for the single-source renderer.
  let mut single_bodies: Vec<crate::svg_generator::svg_frontend::timeline_panel::single::SingleBody> = Vec::new();

  // The bodies drawn: every fn and method body the fact layer covers
  // (`facts::body_owners`), so facts and drawing cover the same bodies:
  // free fns (nested and in inline `mod`s too), impl methods and trait
  // default methods. Closures are drawn inside the body they are in.
  let owners = crate::facts::body_owners(tcx, &in_target);
  // V2 leaves async code out and says so (`body_columns::omits_async`).
  let mut drawn: HashSet<rustc_hir::def_id::LocalDefId> = owners.iter().copied()
    .filter(|d| !tcx.is_closure_like(d.to_def_id()))
    .filter(|d| !crate::text_oracle::v2::enabled() || !crate::facts::in_async(tcx, *d)).collect();
  // clos1: a closure written directly in a drawn body (not an `async`
  // block's or closure's coroutine) is drawn inline, right after that body:
  // its own locals get columns on its rows, and its captures' effects are
  // drawn on the enclosing body's columns (`single::closure_captures`).
  let mut inline_closures: HashMap<rustc_hir::def_id::LocalDefId, Vec<rustc_hir::def_id::LocalDefId>> = HashMap::new();
  for d in owners.iter().copied().filter(|d| crate::facts::draws_inline(tcx, *d)) {
    let Some(parent) = tcx.opt_parent(d.to_def_id()).and_then(|p| p.as_local()) else { continue };
    if drawn.contains(&parent) {
      let mut root=parent;
      while tcx.is_closure_like(root.to_def_id()) {root=tcx.local_parent(root)}
      inline_closures.entry(root).or_default().push(d);
      drawn.insert(d);
    }
  }
  // What to do, in item order (struct fields' annotations and the bodies
  // share the hash counter): `// rustviz: hide` markers are applied here.
  enum Step<'a> { Fields(&'a [rustc_hir::FieldDef<'a>]), Body(rustc_hir::def_id::LocalDefId) }
  let mut steps: Vec<Step<'_>> = Vec::new();
  for id in tcx.hir_free_items() {
    let item = tcx.hir_item(id);
    // Compiler-generated items — chiefly the impls that
    // `#[derive(Debug, Clone, PartialEq, ..)]` expands to — have
    // macro-expansion spans that point at the `#[derive]` attribute.
    // Visiting their bodies drew ghost timelines (`self`, `f` from
    // `Debug::fmt`) on the attribute's line for code the student
    // never wrote. Calls to these impls from user code still go
    // through the normal call-site handling.
    if is_generated_item(item) || !in_target(item.span) {
      continue;
    }
    // `// rustviz: hide` on a struct, enum, union, impl, use, trait, type
    // alias, const or static (#814): drop the whole item (leading
    // attributes, so `#[derive(..)]`, included) from the code panel, as for
    // a hidden fn. A hidden `impl` or `trait` is not traced either, like a
    // hidden fn. `fn`s handle their own marker below; a marker on a `mod`
    // or anywhere else hides nothing.
    if !matches!(item.kind, ItemKind::Fn { .. } | ItemKind::Mod(..)) {
      let sm = tcx.sess.source_map();
      let first = sm.row_of(item.span).0;
      let last = sm.end_row_of(item.span).0;
      let mut start = first;
      while start >= 2
        && a_map.get(&(start - 1)).map(|l| l.trim_start().starts_with("#[")).unwrap_or(false)
      {
        start -= 1;
      }
      if (start..=first).any(|l| hide_marker_lines.contains(&l)) {
        for l in start..=last {
          hidden_source_lines.insert(l);
        }
        if start >= 2 && a_map.get(&(start - 1)).map(|l| l.trim().is_empty()).unwrap_or(false) {
          hidden_source_lines.insert(start - 1);
        }
        if matches!(item.kind, ItemKind::Impl(_) | ItemKind::Trait { .. }) {
          continue;
        }
      }
    }
    match &item.kind {
      ItemKind::Struct(_ident, _generics, rustc_hir::VariantData::Struct { fields, .. }) => steps.push(Step::Fields(fields)),
      ItemKind::Fn { .. } => steps.push(Step::Body(item.owner_id.def_id)),
      _ if crate::text_oracle::v2::enabled() && drawn.contains(&item.owner_id.def_id) => steps.push(Step::Body(item.owner_id.def_id)),
      ItemKind::Impl(imp) => steps.extend(imp.items.iter().map(|i| Step::Body(i.owner_id.def_id))),
      ItemKind::Trait { items, .. } => steps.extend(items.iter().map(|i| Step::Body(i.owner_id.def_id))),
      _ => {}
    }
  }
  // (clos1: each body's inline closures follow it, in source order.)
  let steps: Vec<Step<'_>> = steps.into_iter().flat_map(|step| {
    let closures = match &step { Step::Body(d) => inline_closures.get(d).cloned().unwrap_or_default(), Step::Fields(_) => Vec::new() };
    std::iter::once(step).chain(closures.into_iter().map(Step::Body))
  }).collect();
  // A `hide`-marked fn's lines, signature through closing brace, plus the
  // blank line just above it, leave the code panel. (Before any body is
  // traced: a body's text names lines by the panel's numbers, txfix27
  // C059, and a hidden fn above it shifts them.)
  for step in &steps {
    let Step::Body(def_id) = *step else { continue };
    if !owners.contains(&def_id) || tcx.is_closure_like(def_id.to_def_id()) { continue; }
    let Some(fn_sig) = tcx.hir_node_by_def_id(def_id).fn_sig() else { continue };
    let fn_start_line = tcx.row_of(fn_sig.span).0;
    if !(skip_lines.contains(&fn_start_line) && hide_marker_lines.contains(&fn_start_line)) { continue; }
    let body_end_line = tcx.end_row_of(tcx.hir_body_owned_by(def_id).value.span).0;
    for l in fn_start_line..=body_end_line {
      hidden_source_lines.insert(l);
    }
    if fn_start_line >= 2
      && a_map.get(&(fn_start_line - 1))
        .map(|s| s.trim().is_empty()).unwrap_or(false)
    {
      hidden_source_lines.insert(fn_start_line - 1);
    }
  }
  // (txfix27 C059: the panel numbers the lines it shows 1, 2, …; every
  // "L<n>" a tooltip prints is that number, `row_space::shown_line`.)
  crate::row_space::set_shown_lines((1..=a_map.keys().next_back().copied().unwrap_or(0))
    .filter(|l| !hidden_source_lines.contains(l)).enumerate().map(|(i, l)| (l, i + 1)).collect());
  // (A closure of a body left un-traced by its marker is left too.)
  let mut untraced: HashSet<rustc_hir::def_id::LocalDefId> = HashSet::new();
  // (Each drawn body's start line, for its inline closures' headers.)
  let mut body_lines: HashMap<rustc_hir::def_id::LocalDefId, usize> = HashMap::new();

  for step in steps {
    let def_id = match step {
      Step::Fields(fields) => {
        // annotate all the struct fields (not one a macro wrote: its
        // line is the macro's, maybe in another file)
        for field in fields.iter().filter(|f| !f.span.from_expansion()) {
          let line = tcx.row_of(field.span).0;
          let Some(line_str) = a_map.get(&line) else { continue };
          annotate_struct_field(line_str, &mut owner_to_hash, &mut a_line_map, &mut rap_hash_num, field, &tcx);
        }
        continue;
      }
      Step::Body(def_id) if drawn.contains(&def_id) => def_id,
      Step::Body(_) => continue,
    };
    crate::working_on(Some(def_id));
    let closure = tcx.is_closure_like(def_id.to_def_id());
    if closure && tcx.opt_parent(def_id.to_def_id()).and_then(|p| p.as_local()).is_some_and(|p| untraced.contains(&p)) {
      continue;
    }
    let hir_body = tcx.hir_body_owned_by(def_id);
    let fn_start_line = match tcx.hir_node_by_def_id(def_id).fn_sig() {
      Some(fn_sig) => tcx.row_of(fn_sig.span).0,
      None if closure || crate::text_oracle::v2::enabled() &&
        matches!(tcx.def_kind(def_id),rustc_hir::def::DefKind::Const{..}|rustc_hir::def::DefKind::AssocConst{..}|rustc_hir::def::DefKind::Static{..}) =>
          tcx.row_of(tcx.def_span(def_id)).0,
      None => continue,
    };

    // Marker on the fn signature line — leave the body un-traced. Call
    // sites in non-skipped fns will still emit events whose endpoint is
    // the Function RAP for this fn (created by `add_fn` when the call is
    // visited), so moves into / out of it still appear.
    // (A `hide` marker's lines are in `hidden_source_lines` already,
    // from the pass above the loop.)
    if !closure && skip_lines.contains(&fn_start_line) {
      untraced.insert(def_id);
      continue;
    }

    body_lines.insert(def_id, fn_start_line);
    if closure {
      if let Some(&parent_line) = tcx.opt_parent(def_id.to_def_id()).and_then(|p| p.as_local()).and_then(|p| body_lines.get(&p)) {
        // (A closure in a closure: the columns of both follow those of the
        // function around them, whose lines run on past their code.)
        let around = tcx.opt_parent(def_id.to_def_id()).and_then(|p| drawing_columns.inline_parents.get(&p).copied())
          .filter(|_| crate::text_oracle::v2::enabled());
        drawing_columns.inline_parents.insert(def_id.to_def_id(), around.unwrap_or(parent_line));
      }
    }
    let bwf = portable::get_body_with_borrowck_facts(tcx, def_id);
    let body = &bwf.body;
    let facts = body_facts(def_id);

    // Check explicit unsupported-construct refusals (user macros, multi-place
    // or-patterns, unsupported guard/let-chain reference reassignments).
    crate::body_columns::check_unsupported(tcx, hir_body);

    // Walk-free column registration, single_body, approx_notes,
    // binding_columns, and code-panel annotation.
    if let Some(facts) = facts {
      let mut body_cols = crate::body_columns::register_body(
        tcx, body, hir_body, facts, def_id, fn_start_line,
        &skip_lines, &mut rap_hash_num, &mut drawing_columns, &ctx.bindings,
      );
      let shared = body_cols.shared_columns(&drawing_columns.column_places);
      let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        crate::maybe_fail("model", &facts.func);
        let mut single_body = crate::svg_generator::svg_frontend::timeline_panel::single::single_body(
          tcx, body, bwf, facts, &state_table, def_id, fn_start_line, &shared, &ctx.bindings);
        single_body.closure_drops = crate::svg_generator::svg_frontend::timeline_panel::single::closure_drops(tcx, def_id, &crate_facts.bodies);
        {
          use crate::svg_generator::svg_frontend::timeline_panel::single::closure_inline;
          single_body.capture_marks = closure_inline::capture_marks(tcx, def_id, &crate_facts.bodies, &ctx.bindings, Some(&single_body.model))
            .into_iter().filter(|m| !m.local).collect();
          if closure {
            single_body.closure_frame = Some(closure_inline::frame(tcx, def_id, &ctx.bindings));
            single_body.capture_marks.extend(crate::svg_generator::svg_frontend::timeline_panel::single::closure_param_marks(tcx, def_id, facts));
            if let Some(parent) = tcx.opt_parent(def_id.to_def_id()).and_then(|p| p.as_local()) {
              single_body.capture_marks.extend(closure_inline::capture_marks(tcx, parent, &crate_facts.bodies, &ctx.bindings, None)
                .into_iter().filter(|m| m.local && m.closure == Some(def_id.to_def_id())));
              single_body.never_created = closure_inline::never_created(def_id, parent, &crate_facts.bodies);
            }
          }
        }
        single_body
      }));
      let mut single_body = match built {
        Ok(sb) => sb,
        Err(e) => crate::BodyFailure::caught(&facts.func, &*e).fail(),
      };
      crate::body_columns::finish_body(
        tcx, body, hir_body, facts, &single_body, &mut body_cols,
        def_id, fn_start_line, &mut rap_hash_num,
        &a_map, &mut a_line_map, &mut owner_to_hash, &mut drawing_columns, &ctx.bindings,
      );
      if crate::facts::graph_lines::enabled() {
        single_body.graph = crate::facts::graph_lines::columns(tcx, bwf, facts, &single_body.model.exit_points, &single_body.model.loan_ends(), &single_body.model.unheld_ends(), &|b| single_body.required_arms.get(&b).into_iter()
          .flat_map(|leg| &leg.0).map(|(branch, index)| crate::facts::marks::Arm { branch: branch.0, index: *index }).collect(), &drawing_columns);
        graph_marks.add(crate::facts::graph_lines::marks::list(&single_body.graph.columns));
      }
      let col_lookup = body_cols.column_lookup(&drawing_columns);
      let (notes, explained) = crate::approx_notes::collect(tcx, body, hir_body, facts, &col_lookup);
      approx_notes.extend(notes);
      async_explained.extend(explained);
      single_bodies.push(single_body);
    }
  }

  crate::working_on(None);
  // (The trial's files are written: `only` leaves out today's page.)
  if std::env::var_os("RV3_GRAPH_LINES").is_some_and(|v| v == "only") { std::process::exit(0); }

  // (clos1: the capture marks' statement tags, from their closures' models.)
  crate::svg_generator::svg_frontend::timeline_panel::single::closure_inline::tag_capture_marks(&mut single_bodies);

  // #135 (walkthrough item 8): an async body RustViz omits with no note
  // saying so is refused, never drawn as an empty or partial figure. V2
  // says it once, beside the figure.
  let mut reader_notes: Vec<String> = Vec::new();
  if !crate::text_oracle::v2::enabled() {
    crate::body_columns::check_async(tcx, &async_explained, &|span| in_target(span), &skip_lines);
  } else {
    // (Not for a fn the author hid or asked RustViz to skip.)
    let line = |d: rustc_hir::def_id::DefId| crate::expr_visitor_utils::span_to_line(&tcx.def_span(d), &tcx);
    let shown = |d: rustc_hir::def_id::LocalDefId| !hidden_source_lines.contains(&line(d.to_def_id()))
      && !skip_lines.contains(&line(tcx.typeck_root_def_id(d.to_def_id())));
    if crate::body_columns::omits_async(tcx, &owners, &skip_lines, &hidden_source_lines) {
      reader_notes.push("RustViz doesn't draw what happens inside async code.".to_owned());
    }
    let missing: Vec<_> = crate::facts::written_bodies(tcx, &in_target).into_iter()
      .filter(|d| !tcx.is_closure_like(d.to_def_id()) && shown(*d)).collect();
    // One sentence for each reason, with all the functions it is about.
    let mut why: Vec<(portable::WhyLeftOut, Vec<String>)> = Vec::new();
    for &d in &missing {
      let Some(reason) = portable::left_out(tcx, d) else { continue };
      let name = format!("`{}`", tcx.def_path_str(d.to_def_id()));
      match why.iter_mut().find(|(r, _)| *r == reason) { Some((_, names)) => names.push(name), None => why.push((reason, vec![name])) }
    }
    for (reason, names) in why {
      let one = names.len() == 1;
      let (these, names) = (if one { "this function" } else { "these functions" }, names.join(", "));
      reader_notes.push(match reason {
        portable::WhyLeftOut::Failed => format!("RustViz couldn't draw {these}: {names}. Please report it at {}.", crate::ISSUES_URL),
        portable::WhyLeftOut::TooLarge if one => format!("This function is too large for RustViz to draw (the code its macros make counts too): {names}."),
        portable::WhyLeftOut::TooLarge => format!("These functions are too large for RustViz to draw (the code their macros make counts too): {names}."),
        portable::WhyLeftOut::Refused(reason) => format!("RustViz doesn't draw {these} yet: {names}. The reason: {}.", reason.trim_end_matches('.')),
      });
    }
    if owners.iter().any(|&d| drawn.contains(&d) && shown(d) && crate::facts::has_macro_made_variable(tcx, d)) {
      reader_notes.push("RustViz doesn't draw variables that a macro makes.".to_owned());
    }
    for note in &reader_notes {
      rustc_errors::Diag::<()>::new(tcx.dcx(), rustc_errors::Level::Note, note.clone()).emit();
    }
  }

  // annotate items after visiting all function bodies since we can assign hashes to top-level structures in fn bodies
  for id in tcx.hir_free_items() {
    let item = tcx.hir_item(id);
    if is_generated_item(item) || !in_target(item.span) {
      continue;
    }
    // The fn's name on its line (not a fn a macro wrote: its line is the
    // macro's, maybe in another file).
    let mut annotate_fn = |fn_ident: rustc_span::Ident, line_span: rustc_span::Span| {
      if line_span.from_expansion() || fn_ident.span.from_expansion() {
        return;
      }
      let line = tcx.row_of(line_span).0;
      if let Some(line_str) = a_map.get(&line) {
        annotate_toplevel_fn(fn_ident, line_str, &drawing_columns.functions, &mut a_line_map, &mut rap_hash_num, &tcx);
      }
    };
    match &item.kind {
      ItemKind::Fn { sig: fn_sig, ident: fn_ident, .. } => {
        if fn_ident.as_str() != "main" {
          annotate_fn(*fn_ident, fn_sig.span);
        }
      }
      ItemKind::Enum(_ident, _generics, e_def) => {
        for variant in e_def.variants.iter() {
          // The variant's own name; struct-like variants have no constructor
          // fn (no ctor HirId), and no fn entry in the rap map, so nothing is
          // annotated for them (#907).
          let ctor_name = variant.ident.name.as_str().to_owned();
          let parent_name = tcx.hir_name(tcx.parent_hir_id(variant.hir_id)).as_str().to_owned();
          annotate_enum_variant(ctor_name.as_str(), parent_name.as_str(), variant, &drawing_columns.functions, & mut a_line_map, &tcx);
        }
      }
      ItemKind::Impl(imp) => {
        for item_ref in imp.items.iter() {
          let impl_item = tcx.hir_impl_item(*item_ref);
          if matches!(impl_item.kind, rustc_hir::ImplItemKind::Fn(_, _)) {
            annotate_fn(impl_item.ident, impl_item.ident.span);
          }
        }
      }
      ItemKind::Trait { items: trait_items, .. } => {
        for item_ref in trait_items.iter() {
          let trait_item = tcx.hir_trait_item(*item_ref);
          if matches!(trait_item.kind, rustc_hir::TraitItemKind::Fn(_, rustc_hir::TraitFn::Provided(_))) {
            annotate_fn(trait_item.ident, trait_item.ident.span);
          }
        }
      }

      _ => {}
    }
  }

  let facts = crate::facts::dump(&crate_facts);
  // A failed optional facts serialization must never bypass the V2 audit.
  let v2 = crate::text_oracle::v2::enabled();
  let facts = facts.or_else(|| v2.then(|| serde_json::json!({})));

  // Pass information to svg-generator via explicit RenderCtx
  if v2 { drawing_columns.occurrences.apply(&a_map, &mut a_line_map, &drawing_columns); }
  ctx.columns = drawing_columns.places();
  ctx.bodies = std::rc::Rc::new(single_bodies);
  ctx.contract.set_facts(tcx, &crate_facts, &ctx.bindings);
    match testing_helper.render_vis(a_line_map, drawing_columns, hidden_source_lines, approx_notes, facts, state_table, &mut ctx) {
    Ok(mut rv) => {
      rv.notes = reader_notes;
      if let Some(facts) = &mut rv.facts {
        // Rendering has released its temporary Rc. Only materialize
        // graphs for drawn bodies that actually produced requests.
        // The borrowck bodies are still in this compiler session.
        for body in std::rc::Rc::get_mut(&mut ctx.bodies).expect("finished rendering") {
          if v2 || body.claims.as_ref().is_some_and(|r| r.requested()) {
            let id = body.function.body;
            let f = crate_facts.bodies.iter_mut().find(|f| f.def_id == id).unwrap();
            let mir = &portable::get_body_with_borrowck_facts(tcx, id.expect_local()).body;
            f.cfgs = crate::facts::claims::freeze(tcx, mir);
            body.model.arrival_cfgs.clone_from(&f.cfgs);
          }
        }
        if v2 {
          let export = ctx.contract.enabled();
          // (Lines from the graph have marks this stage knows nothing of.
          // Their texts come from the account.)
          if crate::facts::graph_lines::enabled() {
            let bodies: Vec<_> = ctx.bodies.iter().map(|b| b.function.body).collect();
            let texts = crate::account::texts(tcx, &ctx.marks, &bodies, &crate_facts, ctx.rows.as_ref());
            rv.timeline_panel = crate::svg_generator::svg_frontend::page_texts::put(&rv.timeline_panel, &ctx.marks, &texts);
          }
          let mut none = "<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_owned();
          let timeline = if crate::facts::graph_lines::enabled() { &mut none } else { &mut rv.timeline_panel };
          let (audit, warning) = crate::text_oracle::v2::finish(tcx, &mut rv.code_panel, timeline,
            &ctx.bodies, &crate_facts, export.then(|| &facts["contract"]), &crate::text_oracle::v2::marks::rows(ctx.rows.as_ref()), &ctx.columns);
          if export { facts["tooltip_v2"] = audit; }
          if crate::account::enabled() {
            let bodies: Vec<_> = ctx.bodies.iter().map(|b| b.function.body).collect();
            crate::account::write(tcx, Some(&rv.timeline_panel), &ctx.marks, &bodies, &crate_facts, ctx.rows.as_ref(), "");
            // (The same texts on the trial's lines.)
            if crate::facts::graph_lines::enabled() { crate::account::write(tcx, None, &graph_marks, &bodies, &crate_facts, ctx.rows.as_ref(), ".lines"); }
          }
          if let Some(warning) = warning {
            // The driver runs with `--allow warnings`, which drops a plain `warn`.
            rustc_errors::Diag::<()>::new(tcx.dcx(), rustc_errors::Level::ForceWarning, warning.clone()).emit();
            rv.warnings.push(warning);
          }
        } else {
          let compiler: Vec<_> = ctx.bodies.iter().filter(|b| b.claims.as_ref().is_some_and(|r| r.requested()))
              .filter_map(|b| crate::holders::Body::read(tcx,b.function.body.expect_local())).collect();
          let checker = crate::text_oracle::Checker::new(&compiler);
          let side = crate::svg_generator::svg_frontend::text_claims::finish(
              &mut rv.code_panel, &mut rv.timeline_panel, &ctx.bodies, &crate_facts, &checker);
          if crate::facts::claims::export() { facts["text_claims"] = side; }
        }
        crate::facts::write_dump(facts);
      }
      if !crate::facts::enabled() && !crate::facts::claims::export() { rv.facts = None; }
      Some((testing_helper, rv))
    }
    Err(e) => {
      eprintln!("{}", e);
      None
    }
  }
}
