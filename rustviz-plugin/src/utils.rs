use crate::annotated_source_gen::words::{CodeLines, Word};
use crate::row_space::RowOf;
use anyhow::{Result, anyhow};
use log::info;
use rustc_middle::ty::TyCtxt;
use std::collections::{HashMap, BTreeMap, HashSet};
use std::{path::PathBuf, fs};
use std::env::current_dir;
use crate::rustviz_library::rv::Rustviz;
use std::fs::File;


/// Two flavours of marker we recognise on a `//` line comment.
/// `Skip` keeps the source visible but stops tracing the marked item;
/// `Hide` (fn-only in semantics) additionally removes the entire item
/// from the rendered code panel.
#[derive(Clone, Copy, Debug)]
pub enum SkipKind {
    Skip,
    Hide,
}

/// Recognise `// rustviz: skip` and `// rustviz: hide`. Match the
/// trimmed body of a `//` line comment against one of those keywords
/// (the colon's surrounding whitespace is optional) so trailing prose
/// (`// rustviz: skip — see issue #42`) still counts.
fn line_skip_marker(line: &str) -> Option<(usize, SkipKind)> {
    let comment_start = line.find("//")?;
    let body = line[comment_start + 2..].trim_start();
    let mut rest = body.strip_prefix("rustviz")?.trim_start();
    rest = rest.strip_prefix(':')?.trim_start();
    for &(kw, kind) in &[("skip", SkipKind::Skip), ("hide", SkipKind::Hide)] {
        if let Some(after) = rest.strip_prefix(kw) {
            if after.is_empty() || after.starts_with(|c: char| c.is_whitespace()) {
                return Some((comment_start, kind));
            }
        }
    }
    None
}

/// Respect markers in actual Rust line comments only. Tokenize the
/// whole file so multiline strings and nested block comments cannot
/// hide an unrelated declaration on the same displayed line.
pub(crate) fn source_markers(src:&str)->BTreeMap<usize,(usize,SkipKind)> {
    use rustc_lexer::{tokenize,FrontmatterAllowed,TokenKind};
    let mut markers=BTreeMap::new();
    if !src.contains("rustviz"){return markers}
    let (mut offset,mut line,mut start)=(0usize,1usize,0usize);
    for t in tokenize(src,FrontmatterAllowed::No){
        let end=offset+t.len as usize;
        let text=&src[offset..end];
        if matches!(t.kind,TokenKind::LineComment{doc_style:None}){
            if let Some((0,k))=line_skip_marker(text){markers.insert(line,(offset-start,k));}
        }
        for (i,_) in text.match_indices('\n'){line+=1;start=offset+i+1;}
        offset=end;
    }
    markers
}

// toplevel annotation helpers

/// The byte range, within the text of its line, that `span` covers:
/// what `replace_range` on that line needs. rustc's `col_display` is a
/// *display* column (a tab counts 4, a wide character 2, `é` 1), not a
/// byte offset, so using it to index the line put the markup in the
/// wrong place after a tab or any non-ASCII text, and panicked inside a
/// multi-byte character (#1160). `col` counts characters, which this
/// maps to bytes through the line's own text. `None` if the span isn't
/// on one line or runs past the text.
pub fn span_line_bytes(sm: &rustc_span::source_map::SourceMap, span: rustc_span::Span, line_text: &str) -> Option<(usize, usize)> {
  let (lo_row, lo_col) = sm.row_col_at(span.lo());
  let (hi_row, hi_col) = sm.row_col_at(span.hi());
  if lo_row != hi_row || lo_col > hi_col {
    return None;
  }
  let byte_at = |col: usize| {
    line_text.char_indices().map(|(b, _)| b).chain(std::iter::once(line_text.len())).nth(col)
  };
  Some((byte_at(lo_col)?, byte_at(hi_col)?))
}

pub fn annotate_struct_field (
  line_str: &str,
  hash_map: & mut HashMap<String, usize>,
  a_map: &mut CodeLines,
  hashes: & mut usize,
  field: & rustc_hir::FieldDef,
  m: & TyCtxt
) {
  let name:String = field.ident.as_str().to_owned();
  // `hashes` is the plugin-wide RAP hash counter (`rap_hash_num` in
  // plugin.rs), and struct items are annotated in the same pass that
  // visits fn bodies. It must only ever count up: it used to wrap
  // with `% 10`, so a fn visited after a struct item reused hashes
  // that an earlier fn's variables already had. Timelines are keyed
  // by hash, so those variables were drawn in one column (or the
  // renderer panicked), and `fn_start_lines` got two lines for one
  // hash and kept whichever the HashMap visited last, a different one
  // on each run.
  let hash = *hash_map.entry(name.clone()).or_insert_with(|| {
    let current_hash = *hashes;
    *hashes += 1;
    current_hash
  });

  // Use the *ident* span, not the whole field span. `field.span`
  // covers the entire `x: i32` declaration; replacing that range
  // with just the field name eats the colon + type and the rendered
  // struct definition shows `x,` instead of `x: i32,`.
  let line: usize = m.sess.source_map().row_of(field.ident.span).0;
  let Some((left, right)) = span_line_bytes(m.sess.source_map(), field.ident.span, line_str) else { return };

  a_map.add(line, Word { from: left, to: right, hash: hash as u64, function: false });
}


pub fn annotate_toplevel_fn (
  func_ident: rustc_span::symbol::Ident, 
  line_str: &str, 
  fn_hashes: &HashMap<String, u64>,
  a_map: &mut CodeLines,
  hashes: & mut usize,
  m: &TyCtxt)  {
  let func_name = func_ident.as_str().to_owned();
  let line: usize = m.sess.source_map().row_of(func_ident.span).0;
  let Some((left, right)) = span_line_bytes(m.sess.source_map(), func_ident.span, line_str) else { return };
  let hash = match fn_hashes.get(&crate::expr_visitor_utils::fn_key(&func_name)) {
    Some(&h) => h,
    None => {
      // Count up, never wrap (see `annotate_struct_field`): a wrapped
      // value would reuse a variable's hash, and hovering that
      // variable would also highlight this fn's name.
      let current_hash = *hashes;
      *hashes += 1;
      current_hash as u64
    }
  };


  a_map.add(line, Word { from: left, to: right, hash, function: true });
}

pub fn annotate_enum_variant(
  ctor_name: &str, 
  parent_name: &str,
  variant: & rustc_hir::Variant,
  fn_hashes: &HashMap<String, u64>,
  a_map: &mut CodeLines,
  m: & TyCtxt
) {
  let rap_name = crate::expr_visitor_utils::fn_key(&format!("{}::{}", parent_name, ctor_name));
  if let Some(&hash) = fn_hashes.get(&rap_name) {
    let span = variant.ident.span;
    let line: usize = m.sess.source_map().row_of(span).0;
    let Some((left, right)) = a_map.0.get(&line).and_then(|l| span_line_bytes(m.sess.source_map(), span, &l.text)) else { return };
    a_map.add(line, Word { from: left, to: right, hash, function: true });
  }
}


pub struct RV1Helper {
  source_str: String,
  source_path: PathBuf,
  /// Lines (1-indexed) whose source carries a `// rustviz: skip` or
  /// `// rustviz: hide` marker. Both kinds suppress the marked
  /// item's body trace; `hide` additionally tells the renderer to
  /// remove the whole item from the displayed code panel. The
  /// markers themselves have been stripped from `source_str` and
  /// the returned line map already.
  pub skip_lines: HashSet<usize>,
  /// Subset of `skip_lines` carrying the `hide` keyword (fn-only).
  pub hide_lines: HashSet<usize>,
}

impl RV1Helper {
  pub fn new () -> RV1Helper {
    RV1Helper {
      source_str: String::new(),
      source_path: PathBuf::new(),
      skip_lines: HashSet::new(),
      hide_lines: HashSet::new(),
    }
  }
  /// `root_file` is the source file rustc is compiling as the crate
  /// root (`src/lib.rs` or `src/main.rs`, #752); it falls back to
  /// `src/lib.rs` when rustc doesn't report a real local path.
  pub fn initialize_line_map(&mut self, root_file: Option<PathBuf>) -> Result<BTreeMap<usize, String>> {
    let root = root_file.unwrap_or_else(|| PathBuf::from("src/lib.rs"));
    self.source_path = if root.is_absolute() { root } else { current_dir()?.join(root) };
    info!("source path {:#?}", self.source_path);

    let mut line_map: BTreeMap<usize, String> = BTreeMap::new();

    match fs::read_to_string(self.source_path.clone()) {
      Ok(contents) => {
        // Detect the `// rustviz: skip` marker per line and strip the
        // comment from the displayed source. The line numbering is
        // preserved (we keep blank lines where the marker was the
        // only thing on the line) so spans coming back from rustc —
        // which sees the original file with the comments intact —
        // still index correctly.
        let mut res_str = String::with_capacity(contents.len());
        let mut skip_lines: HashSet<usize> = HashSet::new();
        let mut hide_lines: HashSet<usize> = HashSet::new();
        // rustc drops a leading byte-order mark before it numbers columns
        // (`span_line_bytes` maps its columns through this text), and the
        // code panel shouldn't show one either.
        let contents = contents.strip_prefix('\u{feff}').unwrap_or(&contents);
        let markers=Some(source_markers(contents));
        for (i, line) in contents.lines().enumerate() {
          let marker=markers.as_ref().map_or_else(||line_skip_marker(line),|m|m.get(&(i+1)).copied());
          if let Some((idx, kind)) = marker {
            let line_num = i + 1;
            skip_lines.insert(line_num);
            if matches!(kind, SkipKind::Hide) {
              hide_lines.insert(line_num);
            }
            res_str.push_str(line[..idx].trim_end());
          } else {
            res_str.push_str(line);
          }
          res_str.push('\n');
        }

        self.source_str = res_str.clone();
        self.skip_lines = skip_lines;
        self.hide_lines = hide_lines;

        let lines: Vec<&str> = res_str.lines().collect();
        for (line_num, line_content) in lines.iter().enumerate() {
          line_map.insert(line_num + 1, sanitize_source_line(line_content));
        }
      }

      Err(e) => {
        return Err(anyhow!("Error with reading source file : {}", e));
      }
    }

    //println!("BT MAP: {:#?}", line_map);
    return Ok(line_map);
  }

  #[allow(clippy::too_many_arguments)]
  pub(crate) fn render_vis(
    &mut self,
    code: CodeLines,
    drawing_columns: crate::body_columns::DrawingColumns,
    hidden_source_lines: HashSet<usize>,
    facts: Option<serde_json::Value>,
    ctx: &mut crate::svg_generator::svg_frontend::RenderCtx,
  ) -> Result<Rustviz> {
    let annotated_source_str: String = code.markup();
    ctx.code = code;

    let mut rv = Rustviz::new(&annotated_source_str, &self.source_str, drawing_columns, hidden_source_lines, ctx)?;
    rv.facts = facts;
    Ok(rv)
  }

  pub(crate) fn emit_vis(&mut self, rv: &Rustviz, write_to_cwd: bool) -> Result<()> {
    if write_to_cwd { // write the SVG files
      self.source_path.pop(); // just write to inside cwd
      let code_panel_path: PathBuf = self.source_path.join("vis_code.svg");
      let timeline_panel_path: PathBuf = self.source_path.join("vis_timeline.svg");
      if !code_panel_path.exists(){
        File::create(code_panel_path.clone())?;
      }
      if !timeline_panel_path.exists(){
        File::create(timeline_panel_path.clone())?;
      }
      fs::write(code_panel_path, &rv.code_panel)?;
      fs::write(timeline_panel_path, &rv.timeline_panel)?;
      if let Some(f) = &rv.facts {
        fs::write(self.source_path.join("vis_facts.json"), serde_json::to_string_pretty(f)?)?;
      }
    }
    else {
      // One JSON object on stdout, read by rustviz-lib's `parse_output`.
      println!("{}", serde_json::to_string(rv)?);
    }
    Ok(())
  }
}

/// Replace the code points the plugin gives a meaning of its own in names
/// (`expr_visitor_utils::SCOPE_MARK`) in the user's source. Same UTF-8
/// width (3 bytes) as the replacement character, so byte/column offsets are
/// unchanged.
pub fn sanitize_source_line(line: &str) -> String {
  line.replace(['\u{E000}', '\u{E001}'], "\u{FFFD}")
}

/// `panel` without the characters XML has no way to write (a form feed or
/// another control character in the student's source, U+FFFF): one of them
/// makes the panel broken XML, an error where a page loads it as a file, as
/// mdBook's do. A control character is shown as
/// its picture (`␌`), anything else as U+FFFD.
pub fn xml_chars(panel: String) -> String {
  let illegal = |c: char| matches!(c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}');
  if !panel.contains(illegal) { return panel; }
  panel.chars().map(|c| match c {
    c if !illegal(c) => c,
    c if c < ' ' => char::from_u32(0x2400 + c as u32).unwrap_or('\u{FFFD}'),
    _ => '\u{FFFD}',
  }).collect()
}

/// Asks something of the source at `span`, without a copy of it: calls in calls
/// have as much text as levels (a program of rustc's has 8 MB in one), and
/// most questions are about the first word.
pub(crate) fn written_at<T>(tcx: TyCtxt<'_>, span: rustc_span::Span, ask: impl Fn(&str) -> T) -> Option<T> {
  let mut answer = None;
  let slot = std::cell::RefCell::new(&mut answer);
  let _ = tcx.sess.source_map().span_to_source(span, |source, from, to| {
    if let Some(text) = source.get(from..to) { **slot.borrow_mut() = Some(ask(text)); }
    Ok(())
  });
  answer
}

/// Written code (a snippet of the student's source) on one line, as a
/// sentence quotes it: each run of whitespace becomes one space, and a run
/// that breaks a line next to a bracket or a dot goes (`&v\n    [0]` is
/// `&v[0]`, `Some(\n    s\n)` is `Some(s)`, `x\n    .len()` is `x.len()`),
/// so a pattern or an expression split over lines reads as it would on one
/// line (CR18). Whitespace inside a string literal is part of its value
/// and stays as written (`"a  b"`; bkfix3).
pub fn one_line(text: &str) -> String {
  let mut out = String::with_capacity(text.len());
  let mut chars = text.trim().chars().peekable();
  let mut in_str = false;
  while let Some(c) = chars.next() {
    if in_str {
      out.push(c);
      match c {
        '\\' => { if let Some(n) = chars.next() { out.push(n); } }
        '"' => in_str = false,
        _ => {}
      }
      continue;
    }
    if c == '"' {
      // (A char literal `'"'` opens no string.)
      let char_lit = out.ends_with('\'') && chars.peek() == Some(&'\'');
      if !char_lit { in_str = true; }
      out.push(c);
      continue;
    }
    if !c.is_whitespace() { out.push(c); continue; }
    let mut breaks = c == '\n';
    while let Some(&n) = chars.peek().filter(|n| n.is_whitespace()) { breaks |= n == '\n'; chars.next(); }
    let prev = out.chars().last();
    let next = chars.peek().copied();
    let glued = breaks && (prev.is_some_and(|p| "([{.&*!".contains(p))
      || next.is_some_and(|n| ")]},;.?".contains(n))
      || next.is_some_and(|n| n == '[' || n == '(') && prev.is_some_and(|p| p.is_alphanumeric() || "_)]".contains(p)));
    if !glued { out.push(' '); }
  }
  out
}

#[cfg(test)]
mod one_line_tests {
  use super::one_line;
  #[test]
  fn joins_written_line_breaks() {
    assert_eq!(one_line("&v\n        [0]"), "&v[0]");
    assert_eq!(one_line("Some(\n            s\n        )"), "Some(s)");
    assert_eq!(one_line("x\n    .len()"), "x.len()");
    assert_eq!(one_line("a  +\n  b"), "a + b");
    assert_eq!(one_line("Some(s) if s.len() > 3"), "Some(s) if s.len() > 3");
  }

  // bkfix3: a string literal's spaces are its value; code around it still
  // goes on one line.
  #[test]
  fn literal_whitespace_is_kept() {
    assert_eq!(one_line("s == \"a  b\""), "s == \"a  b\"");
    assert_eq!(one_line("x\n    .len()  +   1"), "x.len() + 1");
    assert_eq!(one_line("f(\"\\\"  \",   '\"',  y)"), "f(\"\\\"  \", '\"', y)");
  }
}

