//! The short form of a text: the same claims in fewer words. It leaves out
//! what only explains, never a condition, a holder, a line or a limit: as in
//! the long form each field of a claim has to be named, else it doesn't
//! compile, and what is left out on purpose is written `field: _`.
use super::claim::*;
use super::closures::Does;

impl Claim {
    /// The sentence in few words, without its full stop.
    #[deny(unused_variables)]
    pub fn brief(&self) -> String {
        up(match self {
            Claim::Moves { what, to } => match to {
                To::Place(t) => format!("{what} moves to {t}"),
                To::Call(f) => format!("{what} moves into {f}"),
                To::ArgumentFor(f) => format!("{what} moves into the argument for {f}"),
                To::ThisCall => format!("{what} moves into this call"),
                To::Drop => format!("{what} moves into drop"),
                To::DropHere => format!("{what} is dropped by drop"),
                To::Closure(Some(f)) => format!("{what} moves into the closure {f}"),
                To::Closure(None) => format!("{what} moves into the closure"),
                To::ClosureFor(f) => format!("{what} moves into the closure for {f}"),
                To::Match => format!("{what} moves into the match"),
                To::Building => format!("{what} moves into a new value"),
                To::Caller(c) => format!("{what} moves to {c}"),
                To::ClosureForCaller(c) => format!("{what} moves into the closure for {c}"),
                To::ValueForCaller(c) => format!("{what} moves into the value for {c}"),
            },
            Claim::OnlyTheReference => "Only the reference ends".into(),
            Claim::CantUseAfter { what, whole, until_new } => format!("{what} can’t be used{} after this{}", if *whole { " as a whole" } else { "" }, if *until_new { " until it gets a new value" } else { "" }),
            Claim::CopiedTo { what, to, into } => format!("Copy of {what} {} {to}", if *into { "into" } else { "to" }),
            Claim::CopiedToCaller { caller, what } => format!("Copy of {what} to {caller}"),
            Claim::CopiedToCallerBorrowed { caller, what } => format!("Copy of {what} to {caller}; what {what} points to stays borrowed while the result is used"),
            Claim::CopiedIntoNew { what, noun } => format!("Copy of {what} into {}", new(noun)),
            Claim::CopiedIntoClosure { what, to } => match to {
                To::Closure(Some(f)) => format!("Copy of {what} into the closure {f}"),
                To::ClosureFor(f) => format!("Copy of {what} into the closure for {f}"),
                To::ClosureForCaller(c) => format!("Copy of {what} into the closure for {c}"),
                _ => format!("Copy of {what} into the closure"),
            },
            Claim::Reads { what, only, also } => format!("{} {what}", if *only { "Only reads" } else if *also { "Also reads" } else { "Reads" }),
            Claim::NotUsedAfter { what } => format!("Last use of {what}"),
            Claim::GoesAlong { whole, from, copied, what } => format!("{from} {} to {whole}, {what} with it", if *copied { "is copied" } else { "moves" }),
            Claim::GoesWithIt { what } => format!("{what} goes with it"),

            Claim::Arrives { noun, inside, copied, to } => format!("The {} inside {inside} {} to {to}", noun.as_deref().unwrap_or("value"), if *copied { "is copied" } else { "moves" }),
            Claim::Gets { what, from } => format!("{what} gets {from}"),
            Claim::NextElement { what, of } => format!("{what} gets the next element of {of}"),
            Claim::NextMoves { noun, to } => format!("Next {noun} moves to {to}"),
            Claim::GetsNext { what, noun } => format!("{what} gets the next {}", noun.as_deref().unwrap_or("value")),
            Claim::CopiedFromInside { of, to } => format!("Copy from inside {of} to {to}"),
            Claim::Goes { what, to, copied } => format!("{what} {} to {to}", if *copied { "is copied" } else { "moves" }),
            Claim::OwnsNow { who, noun } => format!("{who} owns {} now", noun.as_ref().map_or("it".to_owned(), |t| format!("the {t}"))),
            Claim::WaitsForLet { arm, to, line } => format!("{} goes into {to} on L{line}", if *arm { "The arm’s value" } else { "This value" }),
            Claim::GetsAsPart { what, new, whole } => format!("{what} gets {} value with {whole}", if *new { "a new" } else { "its" }),
            Claim::ChangesBehind { through } => format!("Changes the value {through} points to"),
            Claim::HolderBorrows { who, borrows } => format!("{who} {borrows}"),
            Claim::Changes { what, needs_mut } => format!("Changes {what}{}", needs_mut.as_ref().map_or(String::new(), |r| format!("; {r} must be mut"))),
            Claim::ChangesThrough { what, inside, through } => format!("Changes {}{what} through {through}", if *inside { "a value inside " } else { "" }),
            Claim::ChangesInside { what } => format!("Changes the value inside {what}"),
            Claim::PointsTo { what, to, into } => format!("{what} now points {} {to}", if *into { "into" } else { "to" }),
            Claim::NewReference { what } => format!("{what} gets a new reference"),
            Claim::KeepsBorrowed { what } => format!("It keeps {} borrowed", list(what, "and")),
            Claim::GetsNew { what, noun } => format!("{what} gets {}", new(noun)),
            Claim::Old(o) => match o {
                OldOne::Value => "Old value dropped".into(),
                OldOne::ValueOf { what } => format!("Old value of {what} dropped"),
                OldOne::WasEmpty => "Old one was empty".into(),
                OldOne::Dropped => "Old one dropped".into(),
                OldOne::IfAny => "Old one dropped if still there".into(),
                OldOne::Rest => "Rest of the old one dropped".into(),
                OldOne::MovedOut { line } => format!("Old one moved out{}: nothing to drop", on(line)),
                OldOne::HadNone => "No old value: nothing to drop".into(),
                OldOne::PartsMoved { parts } => format!("{} moved out before: nothing left to drop", list(parts, "and")),
                OldOne::NoNeed => "Nothing to drop".into(),
            },
            Claim::ItBorrows { borrows, sure, many: _, who } => format!("It {borrows}: {} while {who} is used", if *sure { "borrowed" } else { "counts as borrowed" }),
            Claim::HoldsNow { what, owns, noun } => format!("{what} now {} {}", verb(*owns), some(noun, "a value")),
            Claim::OneMore { what, noun } => format!("{what}: one more {noun} for the same value"),
            Claim::NotCloned => "No clone of the value".into(),
            Claim::GetsResult { what, noun, of } => format!("{what} gets the {noun} from {of}"),
            Claim::ResultMovesInto { noun, of, to } => format!("The {noun} from {of} moves into {to}"),
            Claim::GetsFromResult { what, of } => format!("{what} gets its value from {of}"),
            Claim::GetsValueOf { what, of } => format!("{what} gets the value of the {of}"),
            Claim::ClosureAt { what, line } => format!("{what} gets this closure on L{line}"),
            Claim::ItCatches { what } => format!("It {}", list(what, "and")),
            Claim::HoldsClosure { what, catches } => format!("{what} holds a closure{}", if catches.is_empty() { String::new() } else { format!(" that {}", list(catches, "and")) }),
            Claim::RunsWhenCalled { what } => format!("Runs only when {what} is called"),
            Claim::Completed { what, whole, line } => format!("{what} gets its value with {whole}, on L{line}"),
            Claim::Passed { caller, moves, noun, to } => format!("{caller} {} {} {} {to}", if *moves { "moves" } else { "passes" }, article(noun), if *moves { "into" } else { "as" }),

            Claim::BorrowMade { by, what, how, then } => {
                let how = how.adverb();
                // (A line that borrows is the mark's own: not named again.)
                let borrows = match by {
                    By::Call(f) => format!("{f} borrows"), By::ThisCall => "This call borrows".into(), By::ThisLine => "Borrows".into(), By::ForLoop => "The for loop borrows".into(),
                    By::Holder(h) => format!("{h} borrows"), By::Closure(h) => format!("The closure {h} borrows"), By::Nobody => String::new(),
                };
                match then {
                    Then::FromHere => format!("{what} is borrowed {how} from here on"),
                    Then::Made => format!("{borrows} {what} {how}"),
                    Then::OnlyHere => format!("{borrows} {what} {how}, only here"),
                    Then::WhenReady => format!("{borrows} {what} {how} once its arguments are ready"),
                    Then::ForLoop => format!("{borrows} {what} {how} until it ends"),
                    Then::For(who) => format!("{borrows} {what} {how} for {who}"),
                    Then::Keeps { who, until } => format!("{borrows} {what} {how} for {who},{until}"),
                    Then::Lasts(until) => format!("{borrows} {what} {how}{until}"),
                    Then::Into(h) => format!("{borrows} {what} {how} for the value of {h}"),
                }
            }
            Claim::LoopKeeps { by, what, how } => format!("{by} borrows {what} {} for the for loop, until it ends", how.adverb()),
            Claim::MayComeFrom { who, what, until } => format!("{who} may come from {what}{}", until.as_ref().map_or(String::new(), |u| format!(": borrowed{u}"))),
            Claim::ArmGets { who, what, by, line } => format!("{who} gets the reference into {what} made by {by} on L{line}: {what} stays borrowed"),
            Claim::IfMatches { who } => format!("If its pattern matches, {who} keeps this borrow"),
            Claim::BorrowLasts(until) => format!("Borrowed{until}"),
            Claim::GoesOnInCaller { caller } => format!("The borrow goes on in {caller}"),
            Claim::ForResult { what, how } => format!("Borrows {what} {} for the result", how.adverb()),
            Claim::IfReturned { caller, what } => format!("If {caller} gets it, {what} stays borrowed while it is used"),
            Claim::CallerGetsFrom { caller, held, from, root } => format!("{} a reference from {from}: {root} stays borrowed while the result is used", if *held { format!("What {caller} gets holds") } else { format!("{caller} gets") }),
            Claim::ComesFromOneOf { what, noun, from } => format!("{what}: {noun} from {}, {} borrowed", list(from, "or"), if from.len() == 2 { "both" } else { "all" }),
            Claim::CallerGetsRef { caller, to } => format!("{caller} gets an immutable reference to {to}"),
            Claim::ResultBorrows { caller, what, how, root } => format!("What {caller} gets borrows {what} {}: {root} stays borrowed while it is used", how.adverb()),
            Claim::ResultInto { caller, how, what, root } => format!("{caller} gets {} reference into {what}: {root} stays borrowed while it is used", article(how.adjective())),

            Claim::BorrowEnds { why, how, of, line } => {
                let ends = format!("{} borrow{} of {} {}", how.adjective(), if of.len() == 1 { "" } else { "s" }, list(of, "and"), match line { Some(l) => format!("ended on L{l}"), None => if of.len() == 1 { "ends".into() } else { "end".into() } });
                match why { Some(Why::LastUse { of, anew: false }) => format!("Last use of {of}{}: {ends}", on(line)), Some(w) => format!("{w}: {ends}"), None => format!("{}{}", ends[..1].to_uppercase(), &ends[1..]) }
            }
            Claim::NotBorrowedAfter { of } => format!("{} no longer borrowed after this", list(of, "and")),
            Claim::StaysBorrowed { what, through, sure } => format!("{what} {} borrowed through {}", if *sure { "stays" } else { "may stay" }, list(through, if *sure { "and" } else { "or" })),
            Claim::Happens(why) => why.to_string(),

            Claim::OutOfScope { what, drops } => match drops {
                Drops::Nothing => format!("{what} goes out of scope"),
                Drops::Value => format!("{what} goes out of scope; dropped"),
                Drops::Noun(t) => format!("{what} goes out of scope; {t} dropped"),
                Drops::With(part) => format!("{what} goes out of scope; {part} dropped with it"),
            },
            Claim::DroppedIfNeeded => "Dropped if its value needs it".into(),
            Claim::DroppedIfThere => "Dropped if it still has its value".into(),
            Claim::DroppedWhen { noun, when } => format!("{} dropped{}", noun.as_deref().unwrap_or("Its value"), when.as_ref().map_or(String::new(), |c| format!(" {}", c.clause()))),
            Claim::OnlyBoxes { moved, many } => format!("{} moved out before: only the empty {} dropped", list(moved, "and"), if *many { "Boxes" } else { "Box" }),
            Claim::MovedBefore { moved } => format!("{} moved out before", list(moved, "and")),
            Claim::RestDropped { of } => format!("Rest of {of} dropped"),
            Claim::LeftDropped => "What is left is dropped".into(),
            Claim::LeftDroppedWhen { when } => format!("What is left is dropped {}", when.clause()),
            Claim::LeftDroppedIfAny => "What is left, if anything, is dropped".into(),
            Claim::TemporaryEmpty { noun } => format!("Everything in the temporary {noun} moved out: nothing to drop"),
            Claim::TemporaryLeft { noun } => format!("What is left of the temporary {noun}, if anything, is dropped"),
            Claim::TemporaryPart { noun } => format!("A part of this temporary {noun} moved out"),
            Claim::TemporaryOnly { noun, when } => format!("This temporary {noun} exists only {}", when.clause()),
            Claim::ThisIs { noun } => format!("Temporary {noun}"),
            Claim::NothingLeft => "Nothing left to drop".into(),
            Claim::ItMovedOut { line, nothing_dropped } => format!("Its value moved out{}{}", on(line), if *nothing_dropped { ": nothing to drop" } else { "" }),
            Claim::NeverGetsValue { what } => format!("{what} never gets a value"),
            Claim::TemporaryDropped { noun, rest, when } => format!("{} {noun} dropped{}", if *rest { "Rest of the temporary" } else { "Temporary" }, when.as_ref().map_or(String::new(), |c| format!(" {}", c.clause()))),
            Claim::TemporaryMaybe { noun } => format!("Temporary {noun}, if there is one, dropped"),
            Claim::PartMovedBefore { what, line } => format!("{what} moved out{} before: not dropped", on(line)),
            Claim::PartOutOfScope { what, whole } => format!("{what} goes out of scope with {whole}"),
            Claim::OnlyThisEnds { what } => format!("Only {what} goes out of scope"),
            Claim::BelongsTo { what, whole: Some(w) } => format!("{what}: in the value {w} points to now"),
            Claim::BelongsTo { what, whole: None } => format!("{what}: in the value it points to"),

            Claim::NotInScope { what, line } => format!("{what} isn’t in scope until L{line}"),
            Claim::LoopItems => "The loop takes its items from here".into(),
            Claim::MovedOut { what, line } => format!("{what} moved out{}", on(line)),
            Claim::CantUse { what, until_new } => format!("{what} can’t be used{}", if *until_new { " until it gets a new value" } else { "" }),
            Claim::DeadCodeCounts { what } => format!("{what} can’t be used: Rust also counts code that never runs"),
            Claim::NoValue { what, yet: true } => format!("{what} has no value yet"),
            Claim::NoValue { what, yet: false } => format!("{what} has no value here: can’t be used"),
            Claim::PartsMovedOut { parts, whole } => format!("{} moved out: {whole} can’t be used as a whole", list(parts, "and")),
            Claim::StillUsable { what } => format!("{} still usable", list(what, "and")),
            Claim::LacksWhen { what, ways, whole } => format!("{}: {what} can’t be used{} here", list(&ways.iter().map(|(l, c)| lacks(l, what, c)).collect::<Vec<_>>(), "and"), if *whole { " as a whole" } else { "" }),
            Claim::GivenBack { what, gone, when } => match gone {
                Lacks::Value => format!("{what} has a value only {}: can’t be used here", when.clause()),
                Lacks::MovedOut { line } => format!("{what} moved out{} and has a value again only {}: can’t be used here", on(line), when.clause()),
                Lacks::Parts(p) => format!("{} moved out; {what} is whole again only {}: can’t be used as a whole here", up(list(p, "and")), when.clause()),
            },
            Claim::Unclear { what, why } => match why {
                Unclear::PartMoved => format!("A part of {what} moved out on some ways: can’t be used as a whole"),
                Unclear::PartGone => format!("A part of {what} moved out on every way: can’t be used as a whole"),
                Unclear::AllOrPart => format!("{what} moved out, all or a part: can’t be used as a whole"),
                Unclear::Nothing => format!("{what} has no value here: can’t be used"),
                Unclear::MayHaveMoved => format!("{what} may have moved out: can’t be used"),
                Unclear::OnSomeWays => format!("{what} has a value on only some ways: can’t be used"),
            },
            Claim::ClosureBorrows { what, how } => format!("The closure borrows {what} {}", how.adverb()),
            // (These two are as short as they can be.)
            Claim::Borrowed { .. } | Claim::Next { .. } => return self.long(),
            Claim::Restricted { what, during, limits, either } => {
                let limits = match limits {
                    Limits::NoUse { what: None } => format!("{what} can’t be used"),
                    Limits::NoUse { what: Some(w) } => format!("no use of {w} or of {what} as a whole"),
                    Limits::NoMove => format!("{what} can’t be moved or assigned to"),
                    Limits::Read { what: Some(w), copy: true } => format!("{what} can be read, {w} not changed"),
                    Limits::Read { what: None, copy: true } => format!("{what} is read-only"),
                    Limits::Read { what: Some(w), copy: false } => format!("{what} can be read, not moved; {w} not changed"),
                    Limits::Read { what: None, copy: false } => format!("{what} is read-only and can’t be moved"),
                };
                let either = match either { Either::No => "", Either::Way => ", either way", Either::Pass => ", on every pass" };
                match during {
                    While::Open => format!("{limits} here{either}"),
                    While::Line(n) => format!("Until L{n}: {limits}{either}"),
                    While::LoopOn(n) => format!("Until the loop on L{n} is over: {limits}{either}"),
                    While::Loop => format!("Until the loop ends: {limits}{either}"),
                    While::Dropped(v) => format!("Until {v} is dropped: {limits}{either}"),
                    While::Used(v) => format!("While {v} is used: {limits}{either}"),
                }
            }
            Claim::NotUsedAnyMore { what, anew: true } => format!("{what} isn’t used again with this value"),
            Claim::NotUsedAnyMore { what, anew: false } => format!("{what} isn’t used any more"),
            Claim::IsReference { what, noun, to, into } => format!("{what}: {noun} {} {to}", if *into { "into" } else { "to" }),
            Claim::IsBorrowing { what, noun, borrows } => format!("{what}: {noun} that {borrows}"),
            Claim::HoldsBorrowing { what, owns, noun, borrows } => format!("{what} {} {} that {borrows}", verb(*owns), some(noun, "a value")),
            Claim::Is { what, noun } => format!("{what} is {}", article(noun)),
            Claim::Holds { what, owns, noun } => format!("{what} {} {}", verb(*owns), some(noun, if *owns { "its value" } else { "a value" })),
            Claim::CanChange { through } => format!("Can be read and changed{}", through.as_ref().map_or(String::new(), |r| format!(" through {r}"))),
            Claim::OnlyReads { because } => format!("Read-only: {because} is an immutable reference"),
            Claim::Assigning { what, noun, copies, .. } => format!("{what}: {}, {} when assigned or passed by value", some(noun, "a value"), if *copies { "copied" } else { "moved" }),
            Claim::LetMoves { what, told: _ } => format!("let {} = {} moves it", what.another(), what.bare()),
            Claim::StaysIn { what, noun, because } => format!("{what}: {}, can’t move out of {}", some(noun, "a value"), match because { Keeps::Reference(r) => r.to_string(), Keeps::Drop { noun } => format!("{}: it implements Drop", article(noun)) }),
            Claim::MustBeMut { what, by, line } => format!("{what} must be mut: {}", by.why(*line)),
            Claim::IsntMut { what } => format!("{what} isn’t mut"),
            Claim::OnlyHoldsMut { what } => format!("{what} isn’t mut; it holds a mutable reference"),
            Claim::NotMut { what, cell } => format!("{what} isn’t mut: {}", if *cell { "no assignment" } else { "read-only" }),

            Claim::ClosureDoes { runs, does, what, when, sure } => {
                let who = match runs { Runs::Each(f) => format!("Each call of {f}"), Runs::Once(f) => format!("The call of {f}"), Runs::Closure => "When run, the closure".into(), Runs::ThisCall => "This call".into() };
                let (verb, end) = match does {
                    Does::Changes => ("change", ""), Does::CanChange => ("change", ""), Does::OnlyReads => ("only read", ""), Does::Borrows => ("borrow", " immutably"),
                    Does::Returns => ("return", ""), Does::Moves => ("move", " out"), Does::Drops => ("drop", ""),
                };
                let when = when.as_ref().map_or(String::new(), |c| format!(" {}", c.clause()));
                if *does == Does::CanChange { format!("{who} can {verb} {what}{end}{when}") }
                else if *sure { format!("{who} {verb}s {what}{end}{when}") } else { format!("{who} may {verb} {what}{end}{when}") }
            }
            Claim::CameWith { caller, what, whole } => format!("{what} comes with {whole} from {caller}"),
            Claim::Barred { what, how, lender, does, line } => {
                let how = how.adjective();
                let act = match does { Next::Moves => "moves", Next::Gets => "changes", Next::Dropped => "drops", Next::Read => "reads", Next::Borrowed { mutably: true } => "borrows mutably", Next::Borrowed { mutably: false } => "borrows immutably" };
                match line {
                    Some(l) => format!("{what} can’t be used any more: it needs the {how} borrow of {lender}, which L{l} {act}"),
                    None => format!("{what} can’t be used after this: it needs the {how} borrow of {lender}, which this line {act}"),
                }
            }
            Claim::GuardReads { what } => format!("The guard can read {what}; {what} gets its value only if the guard is true"),
            Claim::Tested { what } => format!("Checks which pattern {what} matches"),
            Claim::CallerGetsThis { caller, noun } => format!("{caller} gets {} from this line", some(noun, "the value")),
            Claim::PathsMeet => "Paths meet".into(),
            Claim::OneSkips { from, to } => if from == to { format!("One skips L{from}") } else { format!("One skips L{from} to L{to}") },
            Claim::PathEnds => "This path ends here".into(),
            Claim::PathsPart => "Paths part".into(),
            Claim::Skips { from, to, tested } => match (from == to, tested) {
                (true, false) => format!("Skips L{from}"),
                (false, false) => format!("Skips L{from} to L{to}"),
                (true, true) => format!("Doesn’t take the arm on L{from}"),
                (false, true) => format!("Doesn’t take an arm on L{from} to L{to}"),
            },
            Claim::FromLine { line, claim } => format!("From L{line} on: {}", claim.brief()),
            Claim::When { when, claim } => format!("{}{}", when.0, low(&claim.brief())),
            Claim::CallerGetsResult { caller, of } => format!("{caller} gets what {of} returns"),
            Claim::ResultGoesOn { caller, of } => format!("The result of {of} goes into the value for {caller}"),
            Claim::ResultIsTemporary { of } => format!("The result of {of} is temporary"),
            Claim::Static { name, outside: true } => format!("{name}: a static from outside; reading it needs unsafe"),
            Claim::Static { name, outside: false } => format!("{name}: a static; lives as long as the program"),
            Claim::WayNeverRuns => "This way never runs".into(),
            Claim::NoName => "This parameter has no name, so the function can’t use it".into(),
            Claim::Indexes { what } => format!("Copy of {what} for the indexing"),
            Claim::CanKeep { who } => format!("{who} can keep it longer"),
            Claim::Reserved { what } => format!("{what} can still be read until the call starts"),
            Claim::OnlyRestWhen { noun, when } => format!("{} dropped, but {} only what was left of it", noun.as_deref().unwrap_or("It is"), when.clause()),
            Claim::WholeOnly { what, when } => format!("{what} is whole only {}: can’t be used as a whole here", when.clause()),
            Claim::NeverRuns => "Never runs".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::ways::Case;

    fn n(s: &str) -> Name { s.into() }

    /// What a reader has to know is in both forms: the holder, the line, the condition.
    #[test]
    fn the_short_form_keeps_holder_line_and_condition() {
        let keeps = Claim::BorrowMade { by: By::Call("push".into()), what: n("v"), how: How::Mutable, then: Then::Keeps { who: Names::All(vec![n("r")]), until: Until::LastUse { of: Names::All(vec![n("r")]), line: 7, anew: false } } };
        assert_eq!(keeps.long(), "push borrows v mutably, and r keeps this borrow until r’s last use on L7");
        assert_eq!(keeps.brief(), "push borrows v mutably for r, until r’s last use on L7");
        let when = Some(Case("When c is true, ".into()));
        let text = vec![
            Sentence { when: when.clone(), claim: Claim::Moves { what: n("s"), to: To::Place(n("t")) } },
            Sentence { when: when.clone(), claim: Claim::CantUseAfter { what: n("s"), whole: false, until_new: true } },
            Claim::BorrowEnds { why: Some(Why::LastUse { of: n("r"), anew: false }), how: How::Shared, of: vec![n("v")], line: None }.into(),
        ];
        assert_eq!(print_brief(&text), "When c is true, s moves to t; s can’t be used after this until it gets a new value. Either way, last use of r: immutable borrow of v ends.");
    }

    #[test]
    fn a_closures_body_is_told_with_its_condition() {
        let does = |runs, does, when: Option<&str>, sure| Claim::ClosureDoes { runs, does, what: n("count"), when: when.map(|w| Case(w.into())), sure };
        assert_eq!(does(Runs::Each(n("inc")), Does::Changes, None, true).long(), "Each call of inc changes count");
        assert_eq!(does(Runs::Closure, Does::CanChange, None, true).long(), "When the closure runs, it can change count");
        let sometimes = does(Runs::ThisCall, Does::Changes, Some("When the condition on L4 is true, "), true);
        assert_eq!(sometimes.long(), "This call changes count when the condition on L4 is true");
        assert_eq!(sometimes.brief(), sometimes.long());
        assert_eq!(does(Runs::Closure, Does::Moves, None, false).brief(), "When run, the closure may move count out");
    }
}
