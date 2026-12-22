//! S4: structured tooltip statements and the single tooltip serializer.
//!
//! Tooltips are built from structured [`Statement`] / [`LogoNote`] values
//! carrying typed [`PathQualifier`]s, [`StmtKind`]s and sentence [`Clause`]s
//! until one serialization pass (`serialize_tooltip_tagged` / `serialize_plain`).
//! Nothing scans finished SVG attributes and nothing parses generated English
//! back.

use crate::expr_visitor_utils::display_text;
use crate::svg_generator::data::{no_else_case, NO_ELSE_ARM, NO_ELSE_LET_ARM};
use crate::svg_generator::hover_messages::{SPAN_BEGIN, SPAN_END};

const BR: &str = "&lt;br&gt;";
const BULLET: &str = "• ";

/// D43/D46/D58.1: a note attached to a call's `ƒ` logo (`off_row`: describes
/// another row `"At L<n>: …"` or a silent callee `"Inside `f`: …"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LogoNote {
    pub(crate) text: String,
    pub(crate) off_row: bool,
    /// S5: what the note states (`StmtTokens`), for the logo's `data-rv-stmt`.
    pub(crate) tokens: Vec<String>,
    /// d46r1: a statement given its own mark (a call's result or argument,
    /// a value returned), said as a sentence of its own after the mark's
    /// title, never run on from it with ": ".
    pub(crate) sentence: bool,
}

impl LogoNote {
    pub(crate) fn on_row(text: String) -> Self { Self { text, off_row: false, tokens: Vec::new(), sentence: false } }
    pub(crate) fn off_row(text: String) -> Self { Self { text, off_row: true, tokens: Vec::new(), sentence: false } }
}

/// d46r1 (maintainer, 12-12): a mark of its own for statements whose
/// subject has no column, where the drawing has none yet: the ƒ of the
/// call that produces or receives the value, or the return mark of a value
/// returned to the caller. Drawn in the gutter on `row` (a display row),
/// like a call's result handed to the caller; its statements are
/// `logo_notes[id]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OwnMark {
    pub(crate) id: usize,
    pub(crate) row: usize,
    pub(crate) kind: OwnMarkKind,
    /// The identity attributes of what its statements state (`data-rv-
    /// effect`, …), as a dot they were appended to would carry them.
    pub(crate) identity: super::rv_attrs::Identity,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OwnMarkKind {
    /// A call's ƒ: the callee as the student wrote it (`name`), the
    /// logo's own title (`title`, styled) and its colour (`hash`, the
    /// callee's, as its other logos have).
    Call { name: String, title: String, hash: u64 },
    /// A `return` (or tail) handing the caller a value no column holds.
    Return,
}

/// d46r1: the first id of `OwnMark`s, above every given arrow's
/// (`GIVEN_ARROW_IDS`, `1 << 40`).
pub(crate) const OWN_MARK_BASE: usize = 1 << 50;

/// D71.3: an implicit-else path ("the condition is false", "the pattern doesn't
/// match", or "`cond` is false").
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NoElseKind {
    ConditionFalse,
    PatternNoMatch,
    CondExprFalse { plain: String, styled: String },
}

impl NoElseKind {
    pub(crate) fn case_text(&self) -> String {
        match self {
            NoElseKind::ConditionFalse => "the condition is false".to_owned(),
            NoElseKind::PatternNoMatch => "the pattern doesn't match".to_owned(),
            NoElseKind::CondExprFalse { styled, .. } => format!("{styled} is false"),
        }
    }
    pub(crate) fn key(&self) -> String {
        match self {
            NoElseKind::ConditionFalse => format!("path:{NO_ELSE_ARM}"),
            NoElseKind::PatternNoMatch => format!("path:{NO_ELSE_LET_ARM}"),
            NoElseKind::CondExprFalse { plain, .. } => format!("path:condition false: {plain} is false"),
        }
    }
}

/// Semantic kind of a non-arm path qualifier phrase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PhraseKind {
    EarlyReturn { site: String, on_path: bool },
    /// `arm`: the guarded arm's label, when the qualifier is that arm's
    /// guard turning out false (txfix2: the same effect on that arm's path
    /// is then on either path out of the guard).
    GuardFalse { test: String, arm: Option<String> },
    ChainTest,
    BranchOn,
    Other,
}

/// Typed path qualifier attached to a [`Statement`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PathQualifier {
    Arm { plain: String, styled: String },
    NoElse(NoElseKind),
    Phrase { text: String, plain_key: String, comma: bool, kind: PhraseKind },
}

impl PathQualifier {
    pub(crate) fn arm(plain: impl Into<String>, styled: impl Into<String>) -> Self {
        PathQualifier::Arm { plain: plain.into(), styled: styled.into() }
    }

    /// Build a qualifier from raw arm label(s) (`NO_ELSE_ARM`, `NO_ELSE_LET_ARM`,
    /// `"condition false: …"`, or `" / "`-joined nested arm labels).
    pub(crate) fn from_arm_label(raw: &str, style: impl Fn(&str) -> String) -> Self {
        if raw == NO_ELSE_ARM { return PathQualifier::NoElse(NoElseKind::ConditionFalse); }
        if raw == NO_ELSE_LET_ARM { return PathQualifier::NoElse(NoElseKind::PatternNoMatch); }
        if !raw.contains(" / ") {
            if let Some(rest) = raw.strip_prefix("condition false: ").and_then(|r| r.strip_suffix(" is false")) {
                let plain = rest.replace('`', "");
                let styled: String = rest.split('`').enumerate().map(|(i, p)| if i % 2 == 1 { style(p) } else { p.to_owned() }).collect();
                return PathQualifier::NoElse(NoElseKind::CondExprFalse { plain, styled });
            }
        }
        if raw.split(" / ").any(|p| no_else_case(p).is_some()) {
            let text = crate::svg_generator::hover_messages::on_arm_path(raw, &style);
            let plain_key = crate::svg_generator::hover_messages::on_arm_path(raw, |s| s.to_owned());
            let kind = if plain_key.starts_with("On ") { PhraseKind::BranchOn } else { PhraseKind::Other };
            return PathQualifier::Phrase { text, plain_key, comma: false, kind };
        }
        let styled = if raw.contains(" / ") && raw.split(" / ").next().is_some_and(|first| matches!(first, "If" | "Else" | "If let")) {
            raw.split(" / ").map(&style).collect::<Vec<_>>().join(" / ")
        } else { style(raw) };
        PathQualifier::Arm { plain: raw.to_owned(), styled }
    }

    pub(crate) fn early_return(site: impl Into<String>, text: impl Into<String>, comma: bool, on_path: bool) -> Self {
        let site = site.into();
        PathQualifier::Phrase { plain_key: format!("early-return:{site}"), text: text.into(), comma, kind: PhraseKind::EarlyReturn { site, on_path } }
    }
    pub(crate) fn guard_false(test: String) -> Self {
        PathQualifier::Phrase { text: format!("If the guard {test} is false"), plain_key: format!("guard-false:{test}"), comma: false, kind: PhraseKind::GuardFalse { test, arm: None } }
    }
    /// `test` empty: a guard too long to quote ("If the guard is false").
    pub(crate) fn guard_false_of_arm(test: String, arm: Option<String>) -> Self {
        let text = if test.is_empty() { "If the guard is false".to_owned() } else { format!("If the guard {test} is false") };
        PathQualifier::Phrase { text, plain_key: format!("guard-false:{test}"), comma: false, kind: PhraseKind::GuardFalse { test, arm } }
    }
    pub(crate) fn chain_test(text: String, plain_key: String) -> Self {
        PathQualifier::Phrase { text, plain_key, comma: false, kind: PhraseKind::ChainTest }
    }
    pub(crate) fn branch_on(text: impl Into<String>, plain_key: impl Into<String>, comma: bool) -> Self {
        PathQualifier::Phrase { text: text.into(), plain_key: plain_key.into(), comma, kind: PhraseKind::BranchOn }
    }
    pub(crate) fn phrase(text: impl Into<String>, plain_key: impl Into<String>, comma: bool) -> Self {
        PathQualifier::Phrase { text: text.into(), plain_key: plain_key.into(), comma, kind: PhraseKind::Other }
    }
    pub(crate) fn key(&self) -> String {
        match self {
            PathQualifier::Arm { plain, .. } => format!("path:{plain}"),
            PathQualifier::NoElse(k) => k.key(),
            PathQualifier::Phrase { kind: PhraseKind::EarlyReturn { site, .. }, .. } => format!("early-return:{site}"),
            PathQualifier::Phrase { plain_key, .. } => format!("phrase:{}", plain_key.to_lowercase()),
        }
    }
    pub(crate) fn is_arm(&self) -> bool { matches!(self, PathQualifier::Arm { .. } | PathQualifier::NoElse(_)) }
    pub(crate) fn is_on_mergeable(&self) -> bool {
        matches!(self, PathQualifier::Arm { .. } | PathQualifier::NoElse(_) | PathQualifier::Phrase { kind: PhraseKind::BranchOn | PhraseKind::EarlyReturn { on_path: true, .. }, .. })
    }
    pub(crate) fn guard_false_test(&self) -> Option<&str> {
        match self { PathQualifier::Phrase { kind: PhraseKind::GuardFalse { test, .. }, .. } => Some(test), _ => None }
    }
    /// The guarded arm whose guard this qualifier says turned out false.
    pub(crate) fn guard_false_arm(&self) -> Option<&str> {
        match self { PathQualifier::Phrase { kind: PhraseKind::GuardFalse { arm: Some(arm), .. }, .. } => Some(arm), _ => None }
    }
    pub(crate) fn is_chain_test(&self) -> bool { matches!(self, PathQualifier::Phrase { kind: PhraseKind::ChainTest, .. }) }
}

/// Semantic tag on a sentence [`Clause`] for `drop_repeated_sentences`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ClauseTag {
    #[default]
    Normal,
    NoPayloadRemains,
    NoResourceDropped,
    NoValueInsideRemains,
    ValueInsideMovedOut,
    PayloadMovedOut,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Clause {
    pub(crate) text: String,
    pub(crate) tag: ClauseTag,
    /// S5: what this clause states (`StmtTokens`): a statement's tokens go
    /// on each of its clauses and stay with the clause through merges, so a
    /// merged line's clauses each keep their own.
    pub(crate) tokens: StmtTokens,
}

impl Clause {
    pub(crate) fn new(text: impl Into<String>) -> Self { Self { text: text.into(), tag: ClauseTag::Normal, tokens: StmtTokens::default() } }
    pub(crate) fn tagged(text: impl Into<String>, tag: ClauseTag) -> Self { Self { text: text.into(), tag, tokens: StmtTokens::default() } }
    /// A clause made from others (a merge rewording them): what they stated.
    pub(crate) fn made_from<'a>(text: impl Into<String>, from: impl IntoIterator<Item = &'a Clause>) -> Self {
        let mut c = Self::new(text);
        for f in from { c.tokens.absorb(&f.tokens); }
        c
    }
}

/// MIR-derived semantic kind of a [`Statement`] for structural `tooltip_merge`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum StmtKind {
    #[default]
    Plain,
    CallerHoldEnd { holder: String, last_use: bool },
    HolderStopsCallerBorrow { holder: String },
    HolderStopsRef { holder: String },
    LastUseIn { holder: String, is_ref: bool },
    LoanContinuesThroughAnother,
    CallerBorrowContinues,
    HandoffContinues,
    CallerBorrowLastUse { holder: String },
    RefPassedToCaller { holder: String, tail: String },
    RefReturnedFrom { holder: String },
    HolderRefReturned { holder: String },
    FormattingBorrow { call: String, place: String },
    SharedRefPassedToCall { place: String, call: String },
    LendTo { place: String, call: Option<String>, through: bool },
    MethodPass { place: String, call: String, through: bool },
    RefState { holder: String, mutable: bool, target_plain: String, target_html: String, initially_plain: Option<String>, is_caller: bool },
    RefBorrows { holder: String, mutable: bool, target_plain: String, generic: bool },
    BoundCopyable { holder: String },
    GoesOutOfScope { holder: String },
    HolderBorrowEnds { holder: String },
    NoLongerBorrowed { place: String, mutable: bool, call: Option<String> },
    AnotherLoanStillLive { place: String },
    LoanNoLongerRestricts { place: String, mutable: bool },
    BorrowEndsWhenCallReturns { place: Option<String>, call: String },
    WriteThroughRef { holder: String, lead: String, tail: String },
    ElementCopy { from_html: String, index: usize, to_plain: String, to_html: String },
}

impl StmtKind {
    pub(crate) fn normalize_display(&mut self) {
        let clean = |s: &mut String| *s = strip_html_spans(s);
        match self {
            StmtKind::Plain | StmtKind::LoanContinuesThroughAnother | StmtKind::CallerBorrowContinues | StmtKind::HandoffContinues => {}
            StmtKind::CallerHoldEnd { holder, .. } | StmtKind::HolderStopsCallerBorrow { holder } | StmtKind::HolderStopsRef { holder }
            | StmtKind::LastUseIn { holder, .. } | StmtKind::RefReturnedFrom { holder } | StmtKind::HolderRefReturned { holder }
            | StmtKind::RefPassedToCaller { holder, .. } | StmtKind::CallerBorrowLastUse { holder } | StmtKind::GoesOutOfScope { holder }
            | StmtKind::HolderBorrowEnds { holder } | StmtKind::BoundCopyable { holder } | StmtKind::WriteThroughRef { holder, .. } => clean(holder),
            StmtKind::FormattingBorrow { call, place } | StmtKind::SharedRefPassedToCall { place, call } | StmtKind::MethodPass { place, call, .. } => { clean(call); clean(place); }
            StmtKind::LendTo { place, call, .. } => { clean(place); if let Some(c) = call { clean(c); } }
            StmtKind::RefState { holder, target_plain, initially_plain, .. } => { clean(holder); clean(target_plain); if let Some(i) = initially_plain { clean(i); } }
            StmtKind::RefBorrows { holder, target_plain, .. } => { clean(holder); clean(target_plain); }
            StmtKind::NoLongerBorrowed { place, call, .. } => { clean(place); if let Some(c) = call { clean(c); } }
            StmtKind::AnotherLoanStillLive { place } | StmtKind::LoanNoLongerRestricts { place, .. } => clean(place),
            StmtKind::BorrowEndsWhenCallReturns { place, call } => { if let Some(p) = place { clean(p); } clean(call); }
            StmtKind::ElementCopy { to_plain, .. } => clean(to_plain),
        }
    }
}

/// S5: the effects a statement states, as `{fn_line}#{effect token}` (and
/// `param:`/`wild:` census tokens), for the teaching-contract checker
/// (`RV3_CONTRACT=1` only: the SVG's `data-rv-stmt`, one entry per
/// serialized tooltip line). Metadata, never text: it takes no part in
/// comparing statements, so it can't change what is drawn.
#[derive(Clone, Debug, Default)]
pub(crate) struct StmtTokens(pub(crate) Vec<String>);

impl PartialEq for StmtTokens {
    fn eq(&self, _: &Self) -> bool { true }
}
impl Eq for StmtTokens {}

impl StmtTokens {
    /// Adds `other`'s tokens (a statement merged into or subsumed by this one).
    pub(crate) fn absorb(&mut self, other: &StmtTokens) {
        for t in &other.0 { if !self.0.contains(t) { self.0.push(t.clone()); } }
    }
}

/// Claim tokens live only on a clause. A line-level deduplication may
/// have lost its clause boundaries. Keep such ids once, marked ambiguous,
/// instead of crediting every proposition in the line.
pub(crate) fn carry_claims(into: &mut [Clause], from: &Clause) {
    if into.is_empty() || !from.tokens.0.iter().any(|t| t.starts_with('@')) {
        return;
    }
    let mut matches = into.iter().enumerate().filter(|(_, c)| no_period(&c.text) == no_period(&from.text));
    let exact = matches.next().map(|(i,_)| i).filter(|_| matches.next().is_none());
    let dest = &mut into[exact.unwrap_or(0)].tokens;
    for t in from.tokens.0.iter().filter(|t| t.starts_with('@')) {
        let token = if exact.is_some() { t.clone() } else { unranged(t) };
        if !dest.0.contains(&token) { dest.0.push(token); }
    }
}

/// Route an individual id to its own unlocated record. It travels
/// with the surviving note but cannot modify any surviving assertion.
pub(crate) fn unranged(t: &str) -> String {
    if t.starts_with("@lost:") { t.to_owned() } else { format!("@lost:{t}") }
}

/// One structured tooltip statement.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Statement {
    pub(crate) bullet: bool,
    pub(crate) panic_leg: bool,
    pub(crate) qualifiers: Vec<PathQualifier>,
    /// The qualifier is the label of the leg the statement's dot is on,
    /// added by the boundary pass: a later pass that knows the path more
    /// exactly may replace it, and merges keep it apart.
    pub(crate) leg_qualifier: bool,
    pub(crate) depending_on_path: bool,
    pub(crate) kind: StmtKind,
    pub(crate) clauses: Vec<Clause>,
    /// S5: what statements it subsumed stated (`StmtTokens`): stated by
    /// every clause of this one. Its own clauses carry their own tokens.
    pub(crate) tokens: StmtTokens,
}

impl Statement {
    pub(crate) fn plain(text: impl Into<String>) -> Self { Self { clauses: vec![Clause::new(text)], ..Self::default() } }
    pub(crate) fn from_clauses(clauses: Vec<Clause>, kind: StmtKind) -> Self { Self { kind, clauses, ..Self::default() } }

    #[cfg(test)]
    pub(crate) fn with_kind(text: impl Into<String>, kind: StmtKind) -> Self { Self { kind, clauses: vec![Clause::new(text)], ..Self::default() } }
    #[cfg(test)]
    pub(crate) fn with_bullet(mut self, bullet: bool) -> Self { self.bullet = bullet; self }
    #[cfg(test)]
    pub(crate) fn with_panic_leg(mut self, panic_leg: bool) -> Self { self.panic_leg = panic_leg; self }
    #[cfg(test)]
    pub(crate) fn with_qualifier(mut self, q: PathQualifier) -> Self { self.qualifiers.push(q); self }
    #[cfg(test)]
    pub(crate) fn with_leg_qualifier(mut self, q: PathQualifier) -> Self { self.qualifiers.push(q); self.leg_qualifier = true; self }
    #[cfg(test)]
    pub(crate) fn with_depending_on_path(mut self, dep: bool) -> Self { self.depending_on_path = dep; self }

    pub(crate) fn qualifier_key(&self) -> String {
        let mut keys: Vec<String> = self.qualifiers.iter().map(PathQualifier::key).collect();
        keys.sort();
        keys.join("|")
    }

    pub(crate) fn render_body(&self) -> String {
        let body = render_clauses(&self.clauses);
        if self.depending_on_path && self.qualifiers.is_empty() && !body.is_empty() {
            format!("Depending on the path, {}", lower_first_plain(&body))
        } else { body }
    }

    pub(crate) fn render_unbulleted(&self) -> String {
        render_with_qualifiers(&self.qualifiers, self.leg_qualifier, &self.render_body())
    }

    pub(crate) fn render_line(&self) -> String {
        let text = self.render_unbulleted();
        if self.bullet { format!("{BULLET}{text}") } else { text }
    }
}

/// txfix5: a sentence followed by another text, the second's start
/// capitalized. Messages start lowercase (`the resource cur points to is
/// …`); `format_note` capitalizes only a tooltip line's start, so a text
/// joined after a full sentence ("Entering None.") must start its own sentence here.
pub(crate) fn then_sentence(first: &str, next: &str) -> String {
    if next.is_empty() { return first.to_owned(); }
    format!("{first} {}", upper_first_plain(next))
}

pub(crate) fn upper_first_plain(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => c.to_ascii_uppercase().to_string() + chars.as_str(),
        _ => text.to_owned(),
    }
}

pub(crate) fn lower_first_plain(text: &str) -> String {
    if text.starts_with(SPAN_BEGIN) { return text.to_owned(); }
    let word = text.split_whitespace().next().unwrap_or("").trim_end_matches([',', ':', ';', '.']);
    let mut chars = text.chars();
    match chars.next() {
        Some(c) if c.is_ascii_uppercase() && word.chars().skip(1).all(|c| c.is_ascii_lowercase()) => c.to_ascii_lowercase().to_string() + chars.as_str(),
        _ => text.to_owned(),
    }
}

pub(crate) fn strip_html_spans(text: &str) -> String {
    display_text(&text.replace(SPAN_BEGIN, "").replace(SPAN_END, ""))
}

pub(crate) fn no_period(text: &str) -> &str {
    text.trim_end().strip_suffix('.').unwrap_or(text.trim_end())
}

pub(crate) fn render_clauses(clauses: &[Clause]) -> String {
    match clauses {
        [] => String::new(),
        [only] => only.text.clone(),
        many => {
            let mut out = String::new();
            for (k, c) in many.iter().enumerate() {
                let piece = c.text.trim();
                if piece.is_empty() { continue; }
                if out.is_empty() { out.push_str(piece); } else {
                    if !out.ends_with(['.', '?', '!']) { out.push('.'); }
                    out.push(' ');
                    if k > 0 { out.push_str(&upper_first_plain(piece)); } else { out.push_str(piece); }
                }
            }
            out
        }
    }
}

pub(crate) fn and_list(items: &[String]) -> String {
    match items.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

pub(crate) fn render_qualifiers_head(qualifiers: &[PathQualifier]) -> String {
    let paths: Vec<String> = qualifiers.iter().filter_map(|q| match q { PathQualifier::Arm { styled, .. } => Some(styled.clone()), _ => None }).collect();
    let cases: Vec<String> = qualifiers.iter().filter_map(|q| match q { PathQualifier::NoElse(k) => Some(k.case_text()), _ => None }).collect();
    let phrases: Vec<String> = qualifiers.iter().filter_map(|q| match q { PathQualifier::Phrase { text, .. } => Some(text.clone()), _ => None }).collect();
    if !cases.is_empty() {
        let case = cases.join(" or ");
        let lead = match paths.len() {
            0 => format!("If {case}"),
            1 => format!("On the {} path and the path where {case}", paths[0]),
            _ => format!("On the {} paths and the path where {case}", and_list(&paths)),
        };
        let rest: String = phrases.iter().map(|p| format!(", and {}", lower_first_plain(p))).collect();
        format!("{lead}{rest}")
    } else {
        let mut parts = Vec::new();
        match paths.len() {
            0 => {}
            1 => parts.push(format!("On the {} path", paths[0])),
            _ => {
                // Factor a shared outer arm prefix (`"P / A"` + `"P / B"` -> `"P / A and B"`)
                // when `P` is a non-trivial match/guard arm so long guards aren't repeated twice.
                let factored = if paths.len() == 2 {
                    paths[0].rsplit_once(" / ").zip(paths[1].rsplit_once(" / ")).and_then(
                        |((p0, t0), (p1, t1))| {
                            (p0 == p1 && strip_html_spans(p0).len() > 8)
                                .then(|| format!("{p0} / {t0} and {t1}"))
                        },
                    )
                } else {
                    None
                };
                let joined = factored.unwrap_or_else(|| and_list(&paths));
                parts.push(format!("On the {joined} paths"));
            }
        }
        parts.extend(phrases);
        parts.iter().enumerate().map(|(i, p)| if i == 0 { p.clone() } else { format!(", and {}", lower_first_plain(p)) }).collect()
    }
}

/// `leg`: the qualifier is the dot's own leg label (`Statement::leg_qualifier`);
/// its sentence ends in a full stop, as every statement that names its path
/// does. (txfix17: the path always comes first, "On the If path: …"; the
/// suffix form "… (on the If path)." is gone.)
pub(crate) fn render_with_qualifiers(qualifiers: &[PathQualifier], leg: bool, body: &str) -> String {
    if qualifiers.is_empty() { return body.to_owned(); }
    if leg && matches!(qualifiers, [PathQualifier::Arm { .. } | PathQualifier::NoElse(_)]) {
        return prefix_path(&render_qualifiers_head(qualifiers), body);
    }
    if let [PathQualifier::Phrase { text, comma: true, .. }] = qualifiers {
        return format!("{text}, {}", lower_first_plain(body));
    }
    format!("{}: {body}", render_qualifiers_head(qualifiers))
}

/// txfix17: `line` said on the path `lead` names ("On the Else path",
/// "If `c` is false"), the path first: "On the Else path: X." Before a
/// line that opens with its own path or condition ("If c is true: X."),
/// "On the Else path, if c is true: X."; a condition lead then reads "On
/// the path where `c` is false, if …", so the two conditions stay apart.
/// A line that already opens with this very lead says it once.
pub(crate) fn prefix_path(lead: &str, line: &str) -> String {
    let line = line.trim_end();
    let line = if line.ends_with(['.', '?', '!']) { line.to_owned() } else { format!("{line}.") };
    if lead_in_names(&line, lead) { return line; }
    if !opens_with_qualifier(&line) { return format!("{lead}: {line}"); }
    let lead = match lead.strip_prefix("If ") {
        Some(case) => format!("On the path where {case}"),
        None => lead.to_owned(),
    };
    format!("{lead}, {}", lower_first_plain(&line))
}

/// `line`'s lead-in (what comes before its first ": ") already says
/// `lead` ("If the loop ends through the `break` at L42, on the If path:
/// …" names "On the If path").
pub(crate) fn lead_in_names(line: &str, lead: &str) -> bool {
    let plain = strip_html_spans(line).to_lowercase();
    let lead = strip_html_spans(lead).to_lowercase();
    plain.split_once(": ").is_some_and(|(head, _)| head == lead || head.starts_with(&format!("{lead}, ")) || head.ends_with(&format!(", {lead}")) || head.contains(&format!(", {lead}, ")))
}

/// A line that begins with its own path or condition lead-in ("If …, …",
/// "On …: …", "When …, …").
fn opens_with_qualifier(line: &str) -> bool {
    let plain = strip_html_spans(line);
    ["If ", "On ", "When ", "Unless ", "Depending on the path"].iter().any(|w| plain.starts_with(w))
}

/// Filter out macro panic-leg statements whenever any other statement exists
/// on the mark (D41.1, replacing the `\u{3}`/`\u{4}` `PANIC_LEG` sentinels).
pub(crate) fn filter_panic_legs<T>(items: Vec<T>, has_other_notes: bool, is_panic: impl Fn(&T) -> bool) -> Vec<T> {
    if (has_other_notes || items.iter().any(|x| !is_panic(x))) && items.iter().any(&is_panic) {
        items.into_iter().filter(|x| !is_panic(x)).collect()
    } else { items }
}

/// S5: one tagged statement of a tooltip: the effects it states
/// (`sites::effect_stmt`), its clause's text as written into the tooltip
/// (before the final formatting), and the path qualifier it is read with.
/// The contract check credits it only where both texts are in the final
/// tooltip.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Seg { pub(crate) tokens: Vec<String>, pub(crate) qualifier: String, pub(crate) text: String }

/// Single serializer for structured [`Statement`] lists: filters panic legs,
/// merges/subsumes structurally via `tooltip_merge::consolidate`, formats each
/// line, and XML-escapes bare `<` / `&` in one pass; with each serialized
/// clause's `Seg` (S5, for `data-rv-stmt`).
pub(crate) fn serialize_tooltip_tagged(statements: &[Statement]) -> (String, Vec<Seg>) {
    let kept = filter_panic_legs(statements.to_vec(), false, |s| s.panic_leg);
    let single_after_filter = kept.len() < statements.len() && kept.len() == 1;
    let mut kept: Vec<Statement> = kept.into_iter().filter(|s| s.clauses.iter().any(|c| !c.text.trim().is_empty())).collect();
    if single_after_filter { if let Some(first) = kept.first_mut() { first.bullet = false; } }
    let (lines, segs) = super::tooltip_merge::consolidate_tagged(kept);
    (serialize_formatted_lines(&lines), segs)
}

/// S5: a `data-rv-stmt` value: its segments, space-separated, each
/// `tokens;qualifier;text` with `,` between tokens and every field
/// percent-encoded (`seg_field`), so a space-joined merge of two elements'
/// attributes (`rv_attrs::Identity::merge`) keeps whole segments. Empty when
/// no segment states anything.
pub(crate) fn stmt_attr(segs: &[Seg]) -> String {
    segs.iter().filter(|s| s.tokens.iter().any(|t| !t.starts_with('@'))).map(seg_attr).collect::<Vec<_>>().join(" ")
}

pub(crate) fn seg_attr(s: &Seg) -> String {
    let tokens: Vec<String> = s.tokens.iter().filter(|t| !t.starts_with('@')).map(|t| seg_field(t)).collect();
    format!("{};{};{}", tokens.join(","), seg_field(&s.qualifier), seg_field(&s.text))
}

/// Percent-encodes the separators of `stmt_attr` (and `%` itself).
pub(crate) fn seg_field(text: &str) -> String {
    text.replace('%', "%25").replace(' ', "%20").replace(',', "%2C").replace(';', "%3B").replace('|', "%7C")
}

/// Single serializer for plain tooltips (column headers, simple arrows,
/// inactive-arm strokes, single-line labels) without invoking `tooltip_merge`.
pub(crate) fn serialize_plain(raw: &str) -> String {
    if raw.is_empty() { return String::new(); }
    let lines: Vec<String> = display_text(raw).split(BR).map(str::to_owned).collect();
    serialize_formatted_lines(&lines)
}

fn serialize_formatted_lines(lines: &[String]) -> String {
    let flat: Vec<&str> = lines.iter().flat_map(|l| l.split(BR)).collect();
    let multi = flat.iter().filter(|l| !l.trim().is_empty()).count() > 1;
    flat.iter().map(|line| format_note(line, multi)).collect::<Vec<_>>().join(BR)
}

fn format_note(line: &str, terminate: bool) -> String {
    let clean = display_text(line);
    let (indent, body) = clean.split_at(clean.len() - clean.trim_start().len());
    let (bullet, body) = body.strip_prefix(BULLET).map_or(("", body), |rest| (BULLET, rest));
    let mut parts: Vec<(bool, String)> = Vec::new();
    let mut rest = body;
    while let Some(i) = rest.find(SPAN_BEGIN) {
        let Some(j) = rest[i..].find(SPAN_END).map(|j| i + j + SPAN_END.len()) else { break };
        if i > 0 { parts.push((false, rest[..i].to_owned())); }
        parts.push((true, rest[i..j].to_owned()));
        rest = &rest[j..];
    }
    if !rest.is_empty() { parts.push((false, rest.to_owned())); }

    for (k, (is_code, text)) in parts.iter_mut().enumerate() {
        if *is_code { continue; }
        let mut from = 0;
        while let Some(i) = text[from..].find("..").map(|i| from + i) {
            let run = text[i..].chars().take_while(|&c| c == '.').count();
            if run == 2 && text[i + run..].chars().next().is_none_or(|c| c == ' ')
                && !text[..i].ends_with(|c: char| c.is_ascii_digit() || c.is_whitespace() || matches!(c, '(' | '[' | '{' | ',')) {
                text.replace_range(i..i + 2, ".");
            }
            from = i + run.min(2).max(1);
        }
        if k == 0 {
            if let Some(first) = text.chars().next().filter(char::is_ascii_lowercase) {
                text.replace_range(0..first.len_utf8(), &first.to_ascii_uppercase().to_string());
            }
        }
        *text = escape_xml_attr(text);
    }

    let mut out: String = parts.into_iter().map(|(_, t)| t).collect();
    if terminate {
        out.truncate(out.trim_end().len());
        let closed = out.strip_suffix(')').is_some_and(|h| h.ends_with(['.', '?', '!']));
        if !out.is_empty() && !closed && !out.ends_with(['.', '?', '!', ':']) { out.push('.'); }
    }
    format!("{indent}{bullet}{out}")
}

/// Escape bare `<`, bare `"` and bare `&` (not already starting a valid XML
/// entity) for `data-tooltip-text="..."` XML attribute values.
pub(crate) fn escape_xml_attr(text: &str) -> String {
    if !text.contains(['<', '&', '"']) { return text.to_owned(); }
    let mut out = String::with_capacity(text.len());
    for (i, ch) in text.char_indices() {
        match ch {
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            '&' if !starts_entity(&text[i..]) => out.push_str("&amp;"),
            _ => out.push(ch),
        }
    }
    out
}

fn starts_entity(s: &str) -> bool {
    let Some(name) = s.strip_prefix('&').and_then(|r| r.split_once(';')).map(|(n, _)| n) else { return false };
    if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) { !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()) }
    else if let Some(dec) = name.strip_prefix('#') { !dec.is_empty() && dec.bytes().all(|b| b.is_ascii_digit()) }
    else { matches!(name, "lt" | "gt" | "amp" | "quot" | "apos") }
}

#[cfg(test)]
mod tests {
    #[test]
    fn prefix_path_says_the_path_first_and_once() {
        use super::prefix_path;
        assert_eq!(prefix_path("On the Else path", "g's resource is moved to v"), "On the Else path: g's resource is moved to v.");
        assert_eq!(prefix_path("On the Else path", "If c is true: x is dropped."), "On the Else path, if c is true: x is dropped.");
        assert_eq!(prefix_path("If `c` is false", "If d: x is dropped."), "On the path where `c` is false, if d: x is dropped.");
        assert_eq!(prefix_path("On the If path", "If the loop ends through the `break` at L42, on the If path: k stops."),
            "If the loop ends through the `break` at L42, on the If path: k stops.");
        assert_eq!(prefix_path("On the If path", "On the If path: k stops."), "On the If path: k stops.");
    }

    use super::*;
    use crate::svg_generator::hover_messages::styled_name_html;

    #[test]
    fn escapes_bare_lt_and_amp_without_double_escaping() {
        assert_eq!(
            escape_xml_attr("the Vec<String> & &amp;lt; and &quot;quoted&quot; & &x"),
            "the Vec&lt;String> &amp; &amp;lt; and &quot;quoted&quot; &amp; &amp;x"
        );
    }

    #[test]
    fn capitalizes_plain_start_only_and_keeps_code_span_lowercase() {
        let x = styled_name_html("x");
        assert_eq!(serialize_plain("a shared reference to &lt;T&gt;"), "A shared reference to &lt;T&gt;");
        assert_eq!(serialize_plain(&format!("{x} is moved")), format!("{x} is moved"));
    }

    #[test]
    fn panic_legs_filtered_structurally_without_sentinels() {
        let stmts = vec![
            Statement::plain("x is borrowed").with_bullet(true),
            Statement::plain("On unwind, borrow ends").with_bullet(true).with_panic_leg(true),
        ];
        assert_eq!(serialize_tooltip_tagged(&stmts).0, "X is borrowed");
    }
}

#[test]
fn b2_no_cross_credit() {
    let mut source = Clause::new("One.");
    source.tokens.0.push("@1:1".into());
    let mut dst = Clause::new("Two.");
    dst.tokens.0.push("@1:2".into());
    let mut into = vec![dst];
    carry_claims(&mut into, &source);
    assert!(!into[0].tokens.0.iter().any(|t| t == "@1:1" || t == "@ambiguous"));
    into.push(source.clone());
    carry_claims(&mut into, &source);
    assert!(into[1].tokens.0.iter().any(|t| t == "@1:1"));
}
