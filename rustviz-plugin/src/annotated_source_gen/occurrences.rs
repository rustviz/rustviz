//! Complete the annotations of written identifiers after all of this
//! drawing's bodies have registered their columns. A path and a binding
//! meet by HirId. Two static RAPs meet by the item's DefId. Neither the
//! spelling nor the presentation subscript is a lookup key.
use super::*;
use crate::utils::{span_line_bytes, tspan_markup, MARK_CLOSE, MARK_OPEN};
use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::DefId;
use rustc_lexer::{tokenize, FrontmatterAllowed, LiteralKind, TokenKind};

type Token = (usize, usize, usize);

#[derive(Default)]
pub(crate) struct Occurrences {
    uses: BTreeMap<Token, Option<HirId>>,
    bindings: HashMap<HirId, Option<u64>>,
    definitions: HashMap<DefId, u64>,
    statics: HashMap<u64, DefId>,
}

struct Collect<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    text: &'a BTreeMap<usize, String>,
    cols: &'a BodyColumnIndex,
    dead: &'a HashSet<HirId>,
    out: &'a mut Occurrences,
}

impl Collect<'_, '_> {
    fn record(&mut self, id: HirId, ident: rustc_span::Ident) -> Option<()> {
        let span = ident.span;
        if span.from_expansion() || span.is_dummy() || span.is_empty() {
            return None;
        }
        let line = self.tcx.row_of(span).0;
        let source = self.text.get(&line)?;
        let sm = self.tcx.sess.source_map();
        let (a, z) = span_line_bytes(sm, span, source)?;
        let written = source.get(a..z)?;
        if written.strip_prefix("r#").unwrap_or(written) != ident.name.as_str()
            || sm.span_to_snippet(span).ok()? != written
        {
            return None;
        }
        self.out
            .uses
            .entry((line, a, z))
            .and_modify(|x| {
                if *x != Some(id) {
                    *x = None
                }
            })
            .or_insert(Some(id));
        if let Some((hash, name)) = self.cols.binding(id) {
            let resolved = (!self.cols.skip_raps.contains(name)).then_some(hash);
            self.out
                .bindings
                .entry(id)
                .and_modify(|x| {
                    if *x != resolved {
                        *x = None
                    }
                })
                .or_insert(resolved);
        }
        Some(())
    }
}

impl<'tcx> Visitor<'tcx> for Collect<'_, 'tcx> {
    fn visit_expr(&mut self, e: &'tcx Expr<'tcx>) {
        // A check-only path still resolves to its local. Its written
        // occurrences share the header's colour without adding events.
        if let ExprKind::Path(QPath::Resolved(None, p)) = e.kind {
            match p.res {
                Res::Local(id) if p.segments.len() == 1 => {
                    self.record(id, p.segments[0].ident);
                }
                Res::Def(DefKind::Static { .. }, def) if !self.dead.contains(&e.hir_id) => {
                    if let Some(&(hash, _)) = self.cols.by_static.get(&def) {
                        self.out.statics.insert(hash, def);
                    }
                }
                _ => (),
            }
        }
        // A generated expression can contain a user-written operand, in
        // particular in a for pattern, a try expression or a macro call.
        intravisit::walk_expr(self, e)
    }

    fn visit_pat(&mut self, p: &'tcx Pat<'tcx>) {
        if let PatKind::Binding(_, id, ident, _) = p.kind {
            self.record(id, ident);
        }
        intravisit::walk_pat(self, p)
    }
}

// Lex the original lines together so that multiline raw strings and
// comments cannot supply apparent identifiers. In a format literal
// only rustc's exact local path inside the placeholder qualifies.
fn identifiers(
    lines: &BTreeMap<usize, String>,
    uses: &BTreeMap<Token, Option<HirId>>,
) -> HashSet<Token> {
    let mut source = String::new();
    let mut starts = vec![];
    let mut captures = BTreeMap::new();
    for (&row, s) in lines {
        for (&key @ (_, l, r), id) in uses.range((row, 0, 0)..=(row, s.len(), s.len())) {
            if id.is_some()
                && l > 0
                && s.as_bytes().get(l - 1) == Some(&b'{')
                && matches!(s.as_bytes().get(r), Some(b'}' | b':'))
            {
                captures.insert(source.len() + l, key);
            }
        }
        starts.push((source.len(), row));
        source.push_str(s);
        source.push('\n');
    }
    let mut valid = HashSet::new();
    let mut a = 0;
    for token in tokenize(&source, FrontmatterAllowed::No) {
        let z = a + token.len as usize;
        if matches!(token.kind, TokenKind::Ident | TokenKind::RawIdent) {
            let (start, row) = starts[starts.partition_point(|&(i, _)| i <= a) - 1];
            valid.insert((row, a - start, z - start));
        } else if let TokenKind::Literal {
            kind: LiteralKind::Str { terminated: true } | LiteralKind::RawStr { n_hashes: Some(_) },
            suffix_start,
        } = token.kind
        {
            for (&pos, &key) in captures.range(a..z) {
                if pos + (key.2 - key.1) < a + suffix_start as usize {
                    valid.insert(key);
                }
            }
        }
        a = z;
    }
    valid
}

// Each pre-merge annotation string contains the complete source line
// with one wrapped range. An unfamiliar shape is a reason to leave
// that line alone, never an excuse to overlap a call or a field.
fn occupied(source: &str, s: &str) -> Option<(usize, usize, Option<u64>)> {
    let a = s.find(MARK_OPEN)?;
    let (_, rest) = s[a..].split_once(MARK_CLOSE)?;
    let (token, tail) = rest.split_once(MARK_OPEN)?;
    let suffix = tail.strip_prefix("/tspan")?.strip_prefix(MARK_CLOSE)?;
    let z = a + token.len();
    if source.get(..a)? != s.get(..a)? || source.get(a..z)? != token || source.get(z..)? != suffix {
        return None;
    }
    let header = s[a..].split_once(MARK_CLOSE)?.0;
    let hash = header
        .strip_prefix(MARK_OPEN)?
        .strip_prefix("tspan data-hash=\"")
        .and_then(|h| h.strip_suffix('"'))
        .and_then(|h| h.parse().ok());
    Some((a, z, hash))
}

impl Occurrences {
    pub(super) fn collect<'tcx>(
        &mut self,
        tcx: TyCtxt<'tcx>,
        body: &'tcx hir::Body<'tcx>,
        text: &BTreeMap<usize, String>,
        cols: &BodyColumnIndex,
        dead: &HashSet<HirId>,
    ) {
        let owner = body.value.hir_id.owner.def_id;
        if crate::facts::declared_static(tcx, owner).is_some() {
            if let Some(&(hash, _)) = cols.by_static.get(&owner.to_def_id()) {
                self.definitions.insert(owner.to_def_id(), hash);
            }
        }
        let mut v = Collect {
            tcx,
            text,
            cols,
            dead,
            out: self,
        };
        for arg in body.params {
            v.visit_pat(arg.pat);
        }
        v.visit_expr(body.value);
    }

    pub(crate) fn apply(
        &self,
        lines: &BTreeMap<usize, String>,
        marked: &mut BTreeMap<usize, Vec<String>>,
        drawing: &DrawingColumns,
    ) {
        let valid = identifiers(lines, &self.uses);
        let mut proposals = BTreeMap::<usize, Vec<_>>::new();
        for (&(row, a, z), who) in &self.uses {
            let Some(id) = who else { continue };
            let Some(&Some(hash)) = self.bindings.get(id) else {
                continue;
            };
            if valid.contains(&(row, a, z))
                && drawing.timelines.contains_key(&hash)
                && drawing
                    .column_places
                    .get(&hash)
                    .is_some_and(|ps| ps.iter().any(|p| p.projection.is_empty()))
            {
                proposals.entry(row).or_default().push((a, z, hash));
            }
        }
        for (&row, entries) in marked {
            let Some(text) = lines.get(&row) else {
                continue;
            };
            if entries.first() != Some(text) {
                continue;
            }
            let mut used = vec![];
            for v in entries.iter_mut().skip(1) {
                let Some((a, z, old)) = occupied(text, v) else {
                    used.push((0, text.len()));
                    continue;
                };
                used.push((a, z));
                if let Some(hash) = old
                    .and_then(|h| self.statics.get(&h))
                    .and_then(|id| self.definitions.get(id))
                {
                    // Keep the complete original path (including any
                    // module prefix) at exactly the original offsets.
                    if old != Some(*hash) && drawing.timelines.contains_key(hash) {
                        let mut replacement = text.clone();
                        replacement.replace_range(a..z, &tspan_markup(&text[a..z], *hash, false));
                        *v = replacement;
                    }
                }
            }
            for &(a, z, hash) in proposals.get(&row).into_iter().flatten() {
                if used.iter().any(|&(l, h)| l < z && a < h) {
                    continue;
                }
                let mut replacement = text.clone();
                replacement.replace_range(a..z, &tspan_markup(&text[a..z], hash, false));
                entries.push(replacement);
                used.push((a, z));
            }
        }
    }
}
