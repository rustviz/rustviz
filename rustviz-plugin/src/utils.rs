use crate::row_space::RowOf;
use anyhow::{Result, anyhow};
use log::info;
use rustc_middle::ty::TyCtxt;
use crate::svg_generator::data::ApproxNote;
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
  a_map: & mut BTreeMap<usize, Vec<String>>,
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

  let mut line_contents = line_str.to_string();
  let replace_with = tspan_markup(&name, hash, false);
  line_contents.replace_range(left..right, &replace_with);
  let v = a_map.get_mut(&line).unwrap();
  if !v.contains(&line_contents) {
    v.push(line_contents);
  }
}


pub fn annotate_toplevel_fn (
  func_ident: rustc_span::symbol::Ident, 
  line_str: &str, 
  fn_hashes: &HashMap<String, u64>,
  a_map: & mut BTreeMap<usize, Vec<String>>,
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


  let mut line_contents = line_str.to_string();
  let replace_with: String = tspan_markup(&func_name, hash, true);
  line_contents.replace_range(left..right, &replace_with);
  let v = a_map.get_mut(&line).unwrap();
  if !v.contains(&line_contents) {
    v.push(line_contents);
  }
}

pub fn annotate_enum_variant(
  ctor_name: &str, 
  parent_name: &str,
  variant: & rustc_hir::Variant,
  fn_hashes: &HashMap<String, u64>,
  a_map: & mut BTreeMap<usize, Vec<String>>,
  m: & TyCtxt
) {
  let rap_name = crate::expr_visitor_utils::fn_key(&format!("{}::{}", parent_name, ctor_name));
  if let Some(&hash) = fn_hashes.get(&rap_name) {
    let span = variant.ident.span;
    let line: usize = m.sess.source_map().row_of(span).0;
    let line_str = &a_map[&line][0];
    let Some((left, right)) = span_line_bytes(m.sess.source_map(), span, line_str) else { return };

    let mut line_contents = line_str.to_string();
    let replace_with = tspan_markup(&ctor_name, hash, true);
    line_contents.replace_range(left..right, &replace_with);
    let v = a_map.get_mut(&line).unwrap();
    if !v.contains(&line_contents) {
      v.push(line_contents);
    }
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
        let markers=crate::text_oracle::v2::enabled().then(||source_markers(contents));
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
    a_map: &mut BTreeMap<usize, Vec<String>>,
    drawing_columns: crate::body_columns::DrawingColumns,
    hidden_source_lines: HashSet<usize>,
    approx_notes: Vec<ApproxNote>,
    mut facts: Option<serde_json::Value>,
    state_table: crate::facts::table::StateTable,
    ctx: &mut crate::svg_generator::svg_frontend::RenderCtx,
  ) -> Result<Rustviz> {
    let annotated_source_str: String = generate_annotated_src(a_map);

    let mut rv = Rustviz::new(&annotated_source_str, &self.source_str, drawing_columns, hidden_source_lines, approx_notes, state_table, ctx)?;
    // RV3_CONTRACT: the coverage check's records, beside the facts.
    if let (Some(contract), Some(serde_json::Value::Object(f))) =
      (ctx.contract.take(), facts.as_mut()) {
      f.insert("contract".to_owned(), contract);
    }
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

/// Delimiters for the `<tspan …>` markup the annotation pass splices into
/// source lines. The real `<`/`>` can't be used directly because the line
/// is HTML-escaped afterwards (see `generate_annotated_src`), so annotations
/// are written as `MARK_OPEN tspan … MARK_CLOSE` and turned into real angle
/// brackets after escaping.
///
/// These are Unicode private-use code points. The previous delimiters were
/// `[_` and `_]`, which ordinary Rust contains (`let [_, b] = pair;`,
/// `[_; 3]`), so user source was turned into raw markup: a broken code panel
/// at best, injected SVG/HTML at worst. Any occurrence of these code points
/// in user source is replaced on ingestion (`sanitize_source_line`), so
/// after that only the annotation pass can produce them.
pub const MARK_OPEN: char = '\u{E000}';
pub const MARK_CLOSE: char = '\u{E001}';

/// `MARK_OPEN tspan data-hash="…" MARK_CLOSE name MARK_OPEN /tspan MARK_CLOSE`,
/// with the extra `class="fn" … hash="…"` attributes for function names.
pub fn tspan_markup(name: &str, hash: impl std::fmt::Display, is_fn: bool) -> String {
  let (o, c) = (MARK_OPEN, MARK_CLOSE);
  if is_fn {
    format!("{o}tspan class=\"fn\" data-hash=\"0\" hash=\"{hash}\"{c}{name}{o}/tspan{c}")
  } else {
    format!("{o}tspan data-hash=\"{hash}\"{c}{name}{o}/tspan{c}")
  }
}

/// Replace any literal marker code points in user source so they can't
/// masquerade as annotation markup. Same UTF-8 width (3 bytes) as the
/// replacement character, so byte/column offsets are unchanged.
pub fn sanitize_source_line(line: &str) -> String {
  line.replace([MARK_OPEN, MARK_CLOSE], "\u{FFFD}")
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

/// Merge a set of annotations of the same source line into a single line
/// that contains every annotation's marker-delimited wrappers.
///
/// Each input string is the underlying source line with zero or more
/// `‹open›name‹/close›` regions inserted (see `annotate_src`; `‹` and `›`
/// stand for `MARK_OPEN` / `MARK_CLOSE`). Stripping every `‹…›` from each
/// input must yield the same underlying text, which
/// is the invariant the merge relies on.
///
/// The original implementation walked `strings[0]` character-by-character and
/// assumed that, between any two consecutive characters of the underlying
/// text, every other string had **at most one** marker. That broke
/// (with `assert_eq!(char_at_i, '[')`) any time two annotations landed at
/// the same source position — increasingly common after rustc 1.91 (HIR
/// span behavior changed). This rewrite tolerates arbitrary numbers of
/// adjacent markers from multiple strings and is robust to inputs whose
/// underlying text mismatches: it falls back to emitting whatever the first
/// non-exhausted string has rather than panicking.
fn union_strings(strings: &Vec<String>) -> String {
  if strings.len() == 1 {
    return strings[0].clone();
  }
  if strings.len() == 2 {
    // Convention: index 0 is the bare source line, index 1 is the only
    // annotated copy — short-circuit to the annotated one.
    return strings[1].clone();
  }

  let bufs: Vec<Vec<char>> = strings.iter().map(|s| s.chars().collect()).collect();
  let mut offsets = vec![0usize; bufs.len()];
  let mut res = String::new();

  loop {
    // Emit every leading `‹…›` marker from any input until none remain.
    // We loop here because two strings can each carry a marker at the same
    // underlying position, and a single string can carry several markers
    // back-to-back (e.g. `‹open›‹close›`).
    let mut emitted_marker = true;
    while emitted_marker {
      emitted_marker = false;
      for k in 0..bufs.len() {
        if offsets[k] < bufs[k].len() && bufs[k][offsets[k]] == MARK_OPEN {
          // Copy from MARK_OPEN through the matching MARK_CLOSE into res,
          // advance offset. (Matching on a plain `[` here used to treat
          // array literals in the source as markers and emit them once per
          // annotated copy of the line: `[1, 2]` -> `[1, 2][1, 2]`.)
          while offsets[k] < bufs[k].len() {
            let c = bufs[k][offsets[k]];
            res.push(c);
            offsets[k] += 1;
            if c == MARK_CLOSE { break; }
          }
          emitted_marker = true;
        }
      }
    }

    // Pick the next underlying char from the first non-exhausted input;
    // advance every input whose next char matches.
    let chosen = bufs.iter().zip(offsets.iter()).find_map(|(buf, &o)| {
      if o < buf.len() { Some(buf[o]) } else { None }
    });
    let Some(ch) = chosen else { break };

    res.push(ch);
    for k in 0..bufs.len() {
      if offsets[k] < bufs[k].len() && bufs[k][offsets[k]] == ch {
        offsets[k] += 1;
      }
    }
  }
  res
}

pub fn generate_annotated_src(annotated_line_map: & mut BTreeMap<usize, Vec<String>>) -> String {
  let mut annotated_str = String::new();
  for (_k, v) in annotated_line_map {
    annotated_str.push_str(&union_strings(v));
    annotated_str.push('\n');
  }
  annotated_str = annotated_str.replace("&", "&amp;");
  annotated_str = annotated_str.replace("<", "&lt;");
  annotated_str = annotated_str.replace(">", "&gt;");
  annotated_str = annotated_str.replace(MARK_OPEN, "<");
  annotated_str = annotated_str.replace(MARK_CLOSE, ">");

  annotated_str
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

