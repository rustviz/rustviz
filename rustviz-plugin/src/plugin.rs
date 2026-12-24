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
  if let Some(mode) = std::env::var_os("RV3_BORDERS") {
    let answer = crate::leaving_out_failures(tcx, || {
        if mode=="typed" {crate::checker::inventory::borders::typed_blocks(tcx)}
        else {crate::checker::inventory::borders::dump(tcx,mode=="verbose",mode!="marked")}
    });
    println!("{answer}");
    return;
  }
  if let Some(mode) = std::env::var_os("RV3_PROJECTION") {
    let answer = crate::leaving_out_failures(tcx, || crate::drawing::inspect(tcx,mode=="table"));
    println!("{answer}");
    return;
  }
  if std::env::var_os("RV3_SURVEY").is_some() {
    let rows = crate::leaving_out_failures(tcx, || crate::checker::inventory::survey(tcx));
    println!("{}",serde_json::to_string(&rows).expect("state survey"));
    return;
  }
  if let Some(mode) = std::env::var_os("RV3_INVENTORY") {
    let answer = crate::leaving_out_failures(tcx, || crate::checker::inventory::collect(tcx,mode=="table"));
    println!("{}",serde_json::to_string(&answer).expect("compiler inventory"));
    return;
  }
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
  let mut a_line_map = crate::annotated_source_gen::words::CodeLines::new(&a_map);
  let mut owner_to_hash: HashMap<String, usize> = HashMap::new();
  let mut drawing_columns = crate::body_columns::DrawingColumns::default();
  let mut rap_hash_num: usize = 1;
  use crate::{checker,drawing,body_columns};
  use crate::svg_generator::svg_frontend::{page_texts,timeline_panel::single::{self,SingleBody}};
  use crate::svg_generator::data::ResourceTy;
  crate::rustc_events::dump(tcx, &in_target);
  let export=std::env::var_os("RV3_FACTS").filter(|v|!v.is_empty() && v!="0");
  let mut inventory=checker::inventory::Inventory::default();
  let mut single_bodies=Vec::new();
  let mut reader_notes=Vec::new();
  let mut hidden=BTreeMap::new();
  let owners:Vec<_>=checker::inventory::owners(tcx).into_iter()
      .filter(|&d|in_target(tcx.def_span(d).source_callsite())).collect();
  let drawn:HashSet<_>=owners.iter().copied().collect();
  // Keep every closure immediately beside the body that encloses it,
  // including the body that rustc builds for an async function.
  let mut inline_closures:HashMap<_,Vec<_>>=HashMap::new();
  for &d in &owners {
      let root=tcx.typeck_root_def_id(d.to_def_id()).expect_local();
      if d!=root && tcx.is_closure_like(d.to_def_id()) {
          inline_closures.entry(root).or_default().push(d);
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
      _ if drawn.contains(&item.owner_id.def_id) => steps.push(Step::Body(item.owner_id.def_id)),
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
  let checking=std::env::var_os("RV3_CHECKS").is_some_and(|v|v=="1");
  let mut witnesses=Vec::new();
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
      None if closure || matches!(tcx.def_kind(def_id),rustc_hir::def::DefKind::Const{..}|rustc_hir::def::DefKind::AssocConst{..}|rustc_hir::def::DefKind::Static{..}) =>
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
        let around = tcx.opt_parent(def_id.to_def_id()).and_then(|p| drawing_columns.inline_parents.get(&p).copied());
        drawing_columns.inline_parents.insert(def_id.to_def_id(), around.unwrap_or(parent_line));
      }
    }
    if let Some(reason)=portable::left_out(tcx,def_id) {
      if !closure {
        let func=tcx.def_path_str(def_id.to_def_id());
        let last=tcx.end_row_of(hir_body.value.span.source_callsite()).0;
        reader_notes.push(match reason {
          portable::WhyLeftOut::TooLarge=>format!("Lines {fn_start_line} to {last} aren’t drawn because `{func}` is too large for RustViz."),
          portable::WhyLeftOut::Refused(reason)=>format!("Lines {fn_start_line} to {last} aren’t drawn. {reason}"),
          portable::WhyLeftOut::Failed=>format!("RustViz couldn't draw this function: `{func}`. Please report it at {}.",crate::ISSUES_URL),
        });
      }
      continue;
    }
    let func=tcx.def_path_str(def_id.to_def_id());
    let working=std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      crate::maybe_fail("facts",&func);
      let t=checker::read_named(tcx,def_id,&ctx.bindings);
      if export.is_some() {
        inventory.add(&t,&portable::get_body_with_borrowck_facts(tcx,def_id).body,true);
      }
      crate::maybe_fail("model",&func);
      let start=body_columns::FunctionStart { body:t.def,line:fn_start_line };
      let mut plan=drawing::project(&t);
      let cols=body_columns::register(tcx,&t,&mut plan,start,&mut rap_hash_num,&mut drawing_columns,&ctx.bindings);
      let graph=plan.draw(&t).unwrap_or_else(|e|panic!("missing endpoint in {func}: {e:?}"));
      if checking {
        let mut witness=checker::inventory::witnesses(&t);
        witness["gap_table"]=plan.inspected_gaps(&t);
        witness["paths"]=plan.inspected_paths(&graph);
        witnesses.push(witness);
      }
      for (&reason,&n) in &graph.hidden.by { *hidden.entry(reason).or_insert(0usize)+=n; }
      for (n,step) in t.steps.iter().enumerate() {
        if step.unlisted==Some(checker::Outside::Assembly) {
          reader_notes.push(format!("Line {} contains inline assembly and isn’t drawn.",t.source.sites[n].row));
        }
      }
      let calls=t.steps.iter().enumerate().filter_map(|(n,s)|{
        let key=((t.def.krate.as_u32(),t.def.index.as_u32()),t.graph.at(n),s.call.as_ref()?.operator);
        Some((n,ResourceTy::Value(drawing_columns.call_raps[&key].clone())))
      }).collect();
      let rows=t.source.sites.iter().map(|q|q.row).collect();
      let closure_frame=(closure && !t.source.coroutine && !tcx.def_span(def_id).from_expansion())
          .then(||single::closure_inline::frame(tcx,def_id,&ctx.bindings));
      crate::annotated_source_gen::annotate_body(tcx,hir_body,&a_map,&mut a_line_map,&owner_to_hash,
          &cols,&mut drawing_columns,&HashSet::new(),&ctx.bindings);
      SingleBody { function:start,fn_line:fn_start_line,closing_line:t.source.last,graph,closure_frame,calls,rows }
    }));
    single_bodies.push(match working {
      Ok(body)=>body,
      Err(e) if e.is::<crate::TooLarge>()=>std::panic::resume_unwind(e),
      Err(e)=>crate::BodyFailure::caught(&func,&*e).fail(),
    });
  }
  crate::working_on(None);
  for note in &reader_notes {
    rustc_errors::Diag::<()>::new(tcx.dcx(),rustc_errors::Level::Note,note.clone()).emit();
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

  let facts=export.as_ref().map(|_| {
    let mut data=serde_json::to_value(inventory).expect("inventory");
    data["identity"]=single_bodies.iter().map(|b|serde_json::json!({
        "fn_line":b.fn_line,"body":b.function.body.index.as_u32(),
        "columns":b.graph.columns.iter().map(|c|(c.drawn.hash,c.slot)).collect::<Vec<_>>()
    })).collect();
    data
  });
  drawing_columns.occurrences.apply(&a_map,&mut a_line_map,&drawing_columns);
  ctx.columns=drawing_columns.places();
  ctx.bodies=std::rc::Rc::new(single_bodies);
  let mut rv=testing_helper.render_vis(a_line_map,drawing_columns,hidden_source_lines,facts,&mut ctx)
      .map_err(|e|eprintln!("{e}")).ok()?;
  rv.notes=reader_notes;
  if checking {
    rv.checks=Some(serde_json::json!({"witnesses":witnesses,"picture":single::inventory(&ctx.bodies),"strands":single::strands(&ctx.bodies), "marks":ctx.marks,"rustc":crate::rustc_events::records(tcx,&in_target),"hidden":hidden}));
  }
  if std::env::var_os("RV_CLAIMS").is_some_and(|v|v=="1") { rv.claims=Some(page_texts::claims(&ctx.marks)); }
  // Conditions quote source too. XML character conversion must include
  // those attributes, even when a string literal contains a control.
  rv.timeline_panel=crate::utils::xml_chars(page_texts::put(
      &rv.timeline_panel,&ctx.marks,&page_texts::Texts::from_marks(&ctx.marks)));
  if let (Some(path),Some(data))=(export.filter(|p|p!="1"),&rv.facts) {
    if let Err(e)=std::fs::write(&path,serde_json::to_vec(data).unwrap()) {
        eprintln!("Could not write the compiler table to {path:?}. {e}");
    }
  }
  Some((testing_helper,rv))
}
