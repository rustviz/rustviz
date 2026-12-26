use crate::checker::RowOf;
use std::collections::{HashMap, BTreeMap, HashSet};
use simplelog::*;
use std::fs::OpenOptions;
use std::path::PathBuf;
use rustc_hir::ItemKind;
use rustc_middle::ty::TyCtxt;
use crate::checker::session;
use crate::RVPluginArgs;
use crate::checker::file::Source;
use crate::rustviz_library::rv::Rustviz;

/// True for top-level items the user did not write: anything whose
/// span comes from a macro expansion, e.g. the `impl Debug for T`
/// that `#[derive(Debug)]` generates. A hand-written impl (even of
/// the same trait) has a plain source span and is still visited.
fn is_generated_item(item: &rustc_hir::Item<'_>) -> bool {
  item.span.from_expansion()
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
    let answer = crate::leaving_out_failures(tcx, || {
      let mut inspection = crate::drawing::Inspection::default();
      let skipped = crate::checker::inventory::projections(tcx, mode=="table", |t,a| inspection.body(t,a));
      inspection.finish(skipped)
    });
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
  let Some((path, rv)) = crate::leaving_out_failures(tcx, || render_crate(tcx, args)) else { return };
  if let Err(e) = rv.emit(path,args.write_to_cwd) {
    eprintln!("{}", e);
  }
}

/// Ask the checker for the page and hand it to the renderer.
pub(crate) fn render_crate(
    tcx: TyCtxt,
    args: &RVPluginArgs,
) -> Option<(PathBuf,Rustviz)> {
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

  let Some(file)=Source::select(tcx,args.file.as_deref()) else {
    if let Some(wanted)=&args.file {
        eprintln!("{wanted} isn't compiled as part of this crate (check its `mod` declaration)");
    } else {
        eprintln!("RustViz couldn't read the crate's source file.");
    }
    std::process::exit(1);
  };
  let in_target=|span|file.has(span);
  let a_map=&file.lines;
  // Filled below with every source line that belongs to a `hide`-
  // marked fn (signature through closing brace, plus the immediately
  // preceding blank line if any — keeps the surrounding spacing
  // tidy when fns at the end of the file are removed).
  let mut hidden_source_lines: HashSet<usize> = HashSet::new();
  let mut a_line_map = rustviz_page::code::CodeLines::new(a_map);
  let mut drawing_columns = checker::columns::DrawingColumns::default();
  let sources = crate::checker::Sources::for_file(&file);
  let mut rap_hash_num: usize = 1;
  use crate::{checker,drawing};
  use rustviz_page::plan::Body;
  crate::checker::inspect::dump(tcx, &in_target);
  let export=std::env::var_os("RV3_FACTS").filter(|v|!v.is_empty() && v!="0");
  let mut inventory=checker::inventory::Inventory::default();
  let mut single_bodies=Vec::new();
  let mut reader_notes=Vec::new();
  let mut hidden=BTreeMap::new();
  let (owners,macro_made)=checker::inventory::target_bodies(tcx,&in_target);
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
      if (start..=first).any(|l| file.hides(l)) {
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
    drawing_columns.links.declarations(tcx,item);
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
    if !file.hides(fn_start_line) { continue; }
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
  let macro_names:Vec<&str>=macro_made.iter()
      .filter(|(line,_)| !hidden_source_lines.contains(line) && !file.marked(*line))
      .map(|(_,name)| name.as_str()).collect();
  if let Some(note)=rustviz_words::macro_written_functions(&macro_names) {
    reader_notes.push(note);
  }
  let panel=rustviz_words::Panel::hiding(hidden_source_lines.into_iter().filter_map(std::num::NonZeroUsize::new));
  // (A closure of a body left un-traced by its marker is left too.)
  let mut untraced: HashSet<rustc_hir::def_id::LocalDefId> = HashSet::new();
  let checking=std::env::var_os("RV3_CHECKS").is_some_and(|v|v=="1");
  let mut witnesses=Vec::new();
  for step in steps {
    let def_id = match step {
      Step::Fields(fields) => {
        // annotate all the struct fields (not one a macro wrote: its
        // line is the macro's, maybe in another file)
        for field in fields.iter().filter(|f| !f.span.from_expansion()) {
          drawing_columns.links.field(&file,&mut a_line_map,field,&mut rap_hash_num);
        }
        continue;
      }
      Step::Body(def_id) if drawn.contains(&def_id) => def_id,
      Step::Body(_) => continue,
    };
    let omitted=session::begin(tcx,def_id);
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
    if !closure && (file.hides(fn_start_line) || sources.skips_item(tcx,def_id,fn_start_line)) {
      untraced.insert(def_id);
      continue;
    }

    let start=drawing_columns.start(tcx,def_id,fn_start_line,closure);
    if let Some(reason)=omitted {
      if !closure {
        let func=tcx.def_path_str(def_id.to_def_id());
        let last=tcx.end_row_of(hir_body.value.span.source_callsite()).0;
        reader_notes.push(match reason {
          checker::budget::WhyLeftOut::TooLarge=>format!("Lines {fn_start_line} to {last} aren’t drawn because `{func}` is too large for RustViz."),
          checker::budget::WhyLeftOut::Refused(reason)=>format!("Lines {fn_start_line} to {last} aren’t drawn. {reason}"),
          checker::budget::WhyLeftOut::Failed=>format!("RustViz couldn't draw this function: `{func}`. Please report it at {}.",crate::ISSUES_URL),
        });
      }
      continue;
    }
    let func=tcx.def_path_str(def_id.to_def_id());
    let working=std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      crate::maybe_fail("facts",&func);
      let t=checker::read_named(tcx,def_id,&sources,&panel);
      if export.is_some() {
        inventory.add(&t,&session::facts(tcx,def_id).body,true);
      }
      crate::maybe_fail("model",&func);
      let mut plan=drawing::plan(&t)?;
      let calls=checker::columns::register(&file,&mut a_line_map,&t,&mut plan,start,&mut rap_hash_num,&mut drawing_columns);
      let mut visits=Vec::new();
      let graph=plan.observed(&t,|steps| {
        if checking {visits.push(plan.evaluated(steps));}
      })?;
      if checking {
        let mut witness=checker::inventory::witnesses(&t);
        witness["gap_table"]=plan.inspected_gaps(&t);
        witness["paths"]=plan.inspected_paths(&graph);
        witness["evaluations"]=serde_json::Value::Array(visits);
        witness["occurrences"]=plan.occurrences();
        witness["joins"]=plan.inspected_joins(&t,&graph);
        witnesses.push(witness);
      }
      for (&reason,&n) in &graph.hidden.by { *hidden.entry(reason).or_insert(0usize)+=n; }
      for (n,step) in t.steps.iter().enumerate() {
        if step.unlisted==Some(checker::Outside::Assembly) {
          reader_notes.push(format!("Line {} contains inline assembly and isn’t drawn.",t.source.sites[n].row));
        }
      }
      let rows=t.source.sites.iter().map(|q|q.row).collect();
      let closure_frame=drawing::closure_frame(&t)?;
      Ok::<_,drawing::Incomplete>(Body { function:start,closing_line:t.source.last,graph,closure_frame,calls,rows })
    }));
    single_bodies.push(match working {
      Ok(Ok(body))=>body,
      Ok(Err(reason))=>crate::BodyFailure::incomplete(&func,&reason).fail(),
      Err(e) if e.is::<crate::TooLarge>()=>std::panic::resume_unwind(e),
      Err(e)=>crate::BodyFailure::caught(&func,&*e).fail(),
    });
  }
  crate::checker::budget::finish();
  for note in &reader_notes {
    rustc_errors::Diag::<()>::new(tcx.dcx(),rustc_errors::Level::Note,note.clone()).emit();
  }

  let facts=export.as_ref().map(|_| {
    let mut data=serde_json::to_value(inventory).expect("inventory");
    data["identity"]=single_bodies.iter().map(|b|serde_json::json!({
        "fn_line":b.function.line.0,"body":b.function.body.0,
        "columns":b.graph.columns.iter().map(|c|(c.drawn.hash,c.slot)).collect::<Vec<_>>()
    })).collect();
    data
  });
  drawing_columns.links.finish(&file,&mut a_line_map,&mut rap_hash_num);
  let observed=checking.then(||crate::checker::inspect::records(tcx,&in_target));
  let figure=rustviz_page::Figure {
      columns:drawing_columns.finish(),
      bodies:single_bodies,
      code:a_line_map,
      syntax:file.tokens.syntax,
      panel,
  };
  if checking {
      serde_json::to_writer(std::io::sink(),&figure).expect("plan");
  }
  let mut panels=figure.render(rustviz_page::Export {
      checks:checking,
      claims:std::env::var_os("RV_CLAIMS").is_some_and(|v|v=="1"),
  });
  if let Some(data)=&mut panels.checks {
      data["rustc"]=serde_json::json!(observed);
      data["witnesses"]=serde_json::json!(witnesses);
      data["hidden"]=serde_json::json!(hidden);
  }
  let rv=Rustviz {panels, facts, warnings:Vec::new(),notes:reader_notes};
  if let (Some(path),Some(data))=(export.filter(|p|p!="1"),&rv.facts) {
    if let Err(e)=std::fs::write(&path,serde_json::to_vec(data).unwrap()) {
        eprintln!("Could not write the compiler table to {path:?}. {e}");
    }
  }
  Some((file.path,rv))
}
