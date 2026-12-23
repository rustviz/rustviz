use crate::svg_generator::data::{InteriorAccess, ResourceAccessPoint, IF_LET_ARM};
use crate::svg_generator::data::{AltRuntime, ArgTie, RcCall, RcDrop, TryMove, ViaCarrier};
use crate::svg_generator::data::{DeepPlace, Function, LoopHead, ImplicitRef, ResourceTy, StoredIn, rc_call_of, returned_closure};

/* Event Dot messages: shows up when someone hovers over a dot */

/// Escape a name (`s`, `p.x`, or an operator such as `<` or `&`) for a
/// tooltip. A tooltip is HTML stored in an SVG attribute that is written
/// without escaping (the span markup around names is already in its
/// escaped form, `&lt;span …&gt;`), so a name needs two levels: `<`
/// becomes `&lt;` in the HTML, which is `&amp;lt;` in the attribute. A
/// bare `<` or `&` made the SVG invalid XML (#376).
///
/// bkfix3: spaces inside a string literal are part of its value (`"   "`
/// is three spaces), but the page shows the tooltip as HTML, which
/// collapses a run of spaces to one. Each space of such a run is written
/// as `&nbsp;` (escaped twice, as above), so the literal reads as written.
/// Spaces outside literals (an expression split over lines) still collapse.
pub fn escape_tooltip_name(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len());
    let mut in_str = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '&' => out.push_str("&amp;amp;"),
            '<' => out.push_str("&amp;lt;"),
            '>' => out.push_str("&amp;gt;"),
            '"' => {
                // (A char literal `'"'` opens no string.)
                let char_lit = !in_str && i > 0 && chars[i - 1] == '\'' && chars.get(i + 1) == Some(&'\'');
                if !char_lit { in_str = !in_str; }
                out.push_str("&amp;quot;");
            }
            '\\' if in_str => {
                out.push('\\');
                // (An escaped character, `\"`, doesn't end the literal.)
                if let Some(&next) = chars.get(i + 1) {
                    match next {
                        '"' => out.push_str("&amp;quot;"),
                        '&' => out.push_str("&amp;amp;"),
                        '<' => out.push_str("&amp;lt;"),
                        '>' => out.push_str("&amp;gt;"),
                        other => out.push(other),
                    }
                    i += 1;
                }
            }
            ' ' if in_str => {
                let run = chars[i..].iter().take_while(|&&c| c == ' ').count();
                if run > 1 {
                    for _ in 0..run { out.push_str("&amp;nbsp;"); }
                } else {
                    out.push(' ');
                }
                i += run;
                continue;
            }
            other => out.push(other),
        }
        i += 1;
    }
    out
}

// What a column holds, as named in tooltips (#274). A Copy type (`i32`,
// `bool`, a `#[derive(Clone, Copy)]` struct) can't implement `Drop`
// (rustc rejects `Copy` + `Drop`, E0184), so it has nothing to clean up
// and nothing "owned" in the drop sense: its columns say "holds a
// value", and the copy / borrow tooltips on them say "value" too.
// A non-Copy type with no drop glue (#484: an iterator over borrowed data,
// a struct of integers that doesn't derive `Copy`) holds a "value" too:
// "resource" means something that needs cleaning up. Callers pass
// `holds_value()` (Copy, or non-Copy with nothing to drop).
// Everything else keeps RustViz's "resource".
fn held(holds_value: bool) -> &'static str {
    if holds_value { "value" } else { "resource" }
}

/* The Event dot does not connect to any arrows, we typically follow the following format:
   ... happens
 */

// An owned (non-ref) function parameter receives its resource from
// whatever the caller passed. The L-shaped arrow on the param's
// timeline visually anchors that "from outside this scope" origin;
// this is its tooltip and the matching dot tooltip.
pub fn event_dot_owner_init_from_caller_value(my_name: &String) -> String {
    format!("{0} is bound to a value from the caller", styled_name_html(my_name))
}

// A Copy parameter (`n: i32`, `c: bool`, `a: Option<i32>`): the caller's
// value is copied in; nothing is owned or moved (#505).
pub fn event_dot_copy_init_from_caller(my_name: &String) -> String {
    format!("{0} is a copy of the caller's value", styled_name_html(my_name))
}

pub fn event_dot_owner_init_from_caller(my_name: &String) -> String {
    let my_name_fmt = styled_name_html(my_name);
    format!("{0} acquires ownership from the caller", my_name_fmt)
}

/// S4: structured drop parenthetical so callers never parse `" (including "`
/// back out of English (`split_drop_note` deleted).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DropNote {
    /// Placed right after "resource", before "is dropped" (e.g. " (including every String it holds)").
    pub holds: String,
    /// Placed after "is dropped" (e.g. Rc/Arc/Weak reference-count note).
    pub after: String,
}

impl DropNote {
    pub fn holds(text: String) -> Self { Self { holds: text, after: String::new() } }
    pub fn after(text: String) -> Self { Self { holds: String::new(), after: text } }
}

// On the first dot of a `ref` / `ref mut` binding into a tuple
// scrutinee's element (`a` in `(Some(ref a), _)` on `(x, y)`, #1363): it
// borrows the part of the temporary tuple that holds x's value, not x,
// whose value was moved into the tuple (#580); the tuple has no column.
// `vars`: one per alternative of an or-pattern that binds it (txfix23 C059).
pub fn approx_note_tuple_elem_borrow(name: &str, vars: &[String], tuple: &str, mutable: bool) -> String {
    let tuple = if tuple.is_empty() { "the temporary tuple".to_owned() } else { format!("the temporary tuple {}", styled_name_html(tuple)) };
    let held = vars.iter().map(|v| format!("{}'s value", styled_name_html(v))).collect::<Vec<_>>().join(" or ");
    format!(
        "({0} {1} borrows the part of {2} that holds {3}; the tuple has no column, so no arrow shows this borrow.)",
        styled_name_html(name), if mutable { "mutably" } else { "immutably" }, tuple, held
    )
}

// A drop of an `Rc` / `Arc` / `Weak` doesn't necessarily free the value
// it points to: it lowers a count, and only the last `Rc` / `Arc` frees
// the value (#373). Appended wherever a drop of such an owner is
// stated; empty for any other owner. RustViz doesn't count references,
// so it can't say whether this is the last one.

pub fn rc_drop_note(rc: Option<RcDrop>) -> String {
    match rc {
        None => String::new(),
        Some(RcDrop::Own(k)) if k.is_weak() => String::from(
            " (a Weak doesn't keep the value alive)"),
        Some(RcDrop::Own(k)) => format!(
            " (for an {0}, that lowers the reference count; the shared value is dropped only if that was its last {0})",
            k.strong_name()),
        Some(RcDrop::Inside { kind, buffer: true, .. }) if kind.is_weak() => String::from(
            " (a Weak doesn't keep its value alive; the collection's own buffer, if it has one, is freed)"),
        Some(RcDrop::Inside { kind, buffer: true, .. }) => format!(
            " (dropping an {0} lowers its reference count, and drops the shared value only if it was the last {0}; the collection's own buffer, if it has one, is freed)",
            kind.strong_name()),
        Some(RcDrop::Inside { kind, many: false, .. }) if kind.is_weak() => String::from(
            " (a Weak doesn't keep its value alive)"),
        Some(RcDrop::Inside { kind, many: true, .. }) if kind.is_weak() => String::from(
            " (the Weaks inside don't keep their values alive)"),
        Some(RcDrop::Inside { kind, many: false, .. }) => format!(
            " (dropping an {0} lowers its reference count, and drops the shared value only if it was the last {0})", kind.strong_name()),
        Some(RcDrop::Inside { kind, many: true, .. }) => format!(
            " (dropping each {0} in it lowers that {0}'s reference count, and drops its shared value only if it was the last {0})", kind.strong_name()),
        Some(RcDrop::Fields(k)) if k.is_weak() => String::from(
            " (its Weak fields don't keep their values alive)"),
        Some(RcDrop::Fields(k)) => format!(
            " (dropping an {0} lowers its reference count, and drops the shared value only if it was the last {0})", k.strong_name()),
    }
}

pub fn arrow_rc_call(fn_name: &String, to_name: &String, call: RcCall) -> String {
    let (fn_fmt, to_fmt) = (styled_name_html(fn_name), styled_name_html(to_name));
    match call {
        RcCall::Clone(k) if k.is_weak() => format!(
            "{0} clones the weak handle without copying the payload, now owned by {1}",
            fn_fmt, to_fmt),
        RcCall::Clone(k) => format!(
            "{0} makes another {1} to the same value (the payload isn't copied), now owned by {2}",
            fn_fmt, k.strong_name(), to_fmt),
        RcCall::Downgrade(k) => format!(
            "{0} makes a Weak pointing to the same value ({1}'s strong count is unchanged; the payload isn't copied), now owned by {2}",
            fn_fmt, k.strong_name(), to_fmt),
    }
}

// `r?` with `r` a non-`Copy` Result / Option moves `r`: `Try::branch`
// takes it by value (#652). On success the value inside goes on to
// `target` (the variable `r?` is bound to, "the caller", or `None`: the
// expression `r?` itself); on failure the function returns early and
// the error (converted with `From`) or the `None` goes to the caller.
// `value`: what `r` holds needs no drop (#484).
pub fn event_dot_move_into_try(my_name: &str, target: Option<&str>, kind: TryMove, value: bool, projected: bool) -> String {
    let name = styled_name_html(my_name);
    let gets = match target {
        Some(t) => format!("{} gets the value inside it", styled_name_html(t)),
        None if projected => format!("`({my_name})?` gives the value inside it"),
        None => format!("`{my_name}?` gives the value inside it"),
    };
    let what = if value { "value" } else { "resource" };
    match kind {
        TryMove::Result => format!(
            "{name}'s {what} is moved into the `?`. If {name} is `Ok`, {gets}. Otherwise the `?` returns early."
        ),
        TryMove::Option => format!(
            "{name}'s {what} is moved into the `?`. If {name} is `Some`, {gets}. Otherwise the `?` returns early."
        ),
        TryMove::Other => format!(
            "{name}'s {what} is moved into the `?`. The `?` either produces an output value or returns early."
        ),
    }
}

pub(crate) fn returned_value_containing(path: &[crate::facts::value_flow::ReturnPart], mut payload: String) -> String {
    use crate::facts::value_flow::ReturnPart;
    for part in path.iter().rev() {
        payload = match part {
            ReturnPart::Tuple(i) => match i {
                0 => format!("a tuple whose first element is {payload}"),
                1 => format!("a tuple whose second element is {payload}"),
                2 => format!("a tuple whose third element is {payload}"),
                _ => format!("a tuple with {payload} at index {i}"),
            },
            ReturnPart::Array(i) => format!("an array with {payload} at index {i}"),
            ReturnPart::Variant(variant, _, 1) => format!("{} holding {payload}", ctor_value_phrase(variant)),
            ReturnPart::Variant(variant, i, _) =>
                format!("{} with {payload} in field {}", ctor_value_phrase(variant), styled_name_html(&i.to_string())),
            ReturnPart::Field(_, ty, field) =>
                format!("{} with {payload} in field {}", ctor_value_phrase(ty), styled_name_html(field)),
        };
    }
    payload
}

pub(crate) fn callable_result(receiver: &str, f: &Function, acquired: Option<bool>) -> String {
    callable_result_at(receiver, f, &f.result_path, acquired)
}

fn callable_result_at(receiver: &str, f: &Function, path: &[crate::facts::value_flow::ReturnPart], acquired: Option<bool>) -> String {
    let callee = styled_name_html(&f.name);
    let invocation = function_invocation(f);
    let verb = if acquired.is_some() { "acquires ownership of" } else { "receives" };
    if let Some(kind) = f.result_try {
        let (condition, payload) = match kind {
            TryMove::Result => (format!("{invocation} returns Ok"), "the value inside it"),
            TryMove::Option => (format!("{invocation} returns Some"), "the value inside it"),
            TryMove::Other => (format!("the `?` produces an output from the result of {invocation}"), "that output"),
        };
        let value = returned_value_containing(path, payload.to_owned());
        return format!("If {condition}, {receiver} {verb} {value}. Otherwise the `?` exits early.");
    }
    let value = match f.inside.as_deref() {
        Some("") => {
            let what = if f.inline_closure { "value" } else { held(acquired.unwrap_or(true)) };
            return format!("{receiver} {verb} a {what} from the call to {callee}");
        }
        Some(wrapper) => {
            let what = if f.inline_closure { "value" } else { held(acquired.unwrap_or(true)) };
            if f.written.is_some() { call_returns(f, &format!("a {what} inside the {wrapper}")) }
            else { format!("a {what} inside the {wrapper} that {invocation} returns") }
        }
        None if acquired.is_some() && path.is_empty() && f.cast_to.is_none() =>
            function_result(f, held(!f.result_is_resource)),
        None => function_result_in_path(f, path),
    };
    format!("{receiver} {verb} {}", returned_value_containing(path, value))
}

/* The Event dot is the source of an arrow, we typically follow the following format: 
   ... to <Resource Owner 1>
 */

// 1   0
//     |
// o<--*   the star event
// |   |
// Only Copy types are copied, so this always says "value" (#274); a
// `&T` being copied has its own message (event_dot_ref_copied).
pub fn event_dot_copy_to(my_name: &String) -> String {
    // update styling
    let my_name_fmt = styled_name_html(my_name);
    
    format!(
        "{0}'s value is copied",
        my_name_fmt
    )
}

// def fn(p):
//  p
//  |
//  *-->   the return event
//
pub fn event_dot_move_to_caller(my_name: &String, holds_value: bool) -> String {
    format!("{0}'s {1} is moved to the caller", styled_name_html(my_name), held(holds_value))
}

pub fn event_dot_copy_to_caller(my_name: &String) -> String {
    let my_name_fmt = styled_name_html(my_name);
    format!(
        "{0}'s value is copied to the caller",
        my_name_fmt
    )
}

/// Returning a shared reference (`&T` is Copy) copies the reference,
/// never the data behind it, so don't say "s's resource is copied".
pub fn event_dot_copy_ref_to_caller(my_name: &String) -> String {
    let my_name_fmt = styled_name_html(my_name);
    format!(
        "a reference from {0} is returned to the caller; the data it points to is not copied",
        my_name_fmt
    )
}

// A reference variable is itself moved (`let r2 = r;` with r: `&mut T`,
// or returned) or copied (`&T` is Copy). Only the reference moves or is
// copied; the resource it points to stays where it is, still owned by
// its lender (#178).
// `pointee_copy`: the referent doesn't need drop, so it's a "value"
// (`&i32`, `&str`), not a "resource" (#551). A `&T` is moved only as
// a field of a struct that is moved (`let hold = other;`, #637):
// `other.r` can't be used after that either.
pub fn event_dot_ref_moved(my_name: &String, to_caller: bool, pointee_copy: bool, is_mut: bool) -> String {
    format!(
        "{0}'s {3} reference is moved{1} (not the {2} it points to)",
        styled_name_html(my_name),
        if to_caller { " to the caller" } else { "" },
        held(pointee_copy),
        if is_mut { "mutable" } else { "immutable" }
    )
}

/// tr3: the call icon of a part with no column of its own passed to a
/// call (`grow(&mut b.name)`, `p.a.push_str(..)` with `p: &mut S`): the
/// part is what is passed, reached through the reference `column` or
/// inside its value; `receiver`: as the method's `self`, borrowed
/// implicitly (`Some(true)`) or not. `by` is already styled.
pub(crate) fn call_title_unseen_part(part: &str, column: &str, by: &str, kind: crate::facts::semantics::LoanKind, through_ref: bool, receiver: Option<bool>) -> String {
    let p = styled_name_html(part);
    let c = styled_name_html(column);
    let whose = if through_ref { format!(" (through {c})") } else { format!(" (part of {c}'s value)") };
    let recv = match receiver { Some(true) => " (as self, implicitly borrowed)", Some(false) => " (as self)", None => "" };
    if kind.exclusive() {
        format!("{p}{whose} is passed to {by} by mutable reference{recv}, which may read or write it")
    } else {
        format!("{p}{whose} is passed to {by} by shared reference{recv}, which may read it")
    }
}

/// sp1 A1: the icon of a part with no column of its own that a closure
/// captures (`|x| { self.n += 1; .. }` passed to `find`): the closure
/// captures the part; nothing passes it to the closure. `by` is the
/// closure, already styled ("the closure passed to find").
pub(crate) fn capture_title_unseen_part(part: &str, column: &str, by: &str, kind: crate::facts::semantics::LoanKind, through_ref: bool) -> String {
    let p = styled_name_html(part);
    let c = styled_name_html(column);
    let whose = if through_ref { format!(" (through {c})") } else { format!(" (part of {c}'s value)") };
    let how = if kind.exclusive() { "mutable" } else { "shared" };
    let subject = by.strip_prefix("the ").map_or_else(|| by.to_owned(), |rest| format!("The {rest}"));
    format!("{subject} captures {p}{whose} by {how} reference")
}

/// S2: who gets a staged value where its `let` finishes, said after the
/// value (`when`): the binding (`dest`), or, with a destructuring pattern,
/// the bindings it takes the value apart into (each gets its part).
pub(crate) fn staged_binding_when(dest: &str, pattern: Option<&[String]>, init: crate::facts::draw_model::LetInit) -> String {
    use crate::facts::draw_model::LetInit;
    let d = styled_name_html(dest);
    let Some(names) = pattern else {
        return match init {
            LetInit::Branch => format!("{d} holds it after the branches join"),
            LetInit::Block => format!("{d} is initialized with it when the block ends"),
            LetInit::Loop => format!("{d} is initialized with it when the loop ends"),
            LetInit::Expr => format!("{d} is initialized with it when the initializer finishes"),
        };
    };
    let (who, get) = pattern_receivers(names);
    match init {
        LetInit::Branch => format!("after the branches join, {who} {get} from it"),
        LetInit::Block => format!("{who} {get} from it when the block ends"),
        LetInit::Loop => format!("{who} {get} from it when the loop ends"),
        LetInit::Expr => format!("{who} {get} from it when the initializer finishes"),
    }
}

/// A destructuring pattern's bindings as the receivers of its value's
/// parts ("a and b", "get their values").
fn pattern_receivers(names: &[String]) -> (String, &'static str) {
    let styled: Vec<String> = names.iter().map(|n| styled_name_html(n)).collect();
    let who = match styled.as_slice() {
        [] => "its bindings".to_owned(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    };
    (who, if names.len() == 1 { "gets its value" } else { "get their values" })
}

/// S2: when `dest` gets its initializer's value (`StagedBinding`), as a
/// sentence of its own.
pub(crate) fn staged_binding_gets(dest: &str, pattern: Option<&[String]>, init: crate::facts::draw_model::LetInit) -> String {
    use crate::facts::draw_model::LetInit;
    let d = styled_name_html(dest);
    if let Some(names) = pattern {
        let (who, get) = pattern_receivers(names);
        return match init {
            LetInit::Branch => format!("{who} {get} from this branch's value after the branches join"),
            LetInit::Block => format!("{who} {get} from the block's value when the block ends"),
            LetInit::Loop => format!("{who} {get} from the loop's value when the loop ends"),
            LetInit::Expr => format!("{who} {get} from the initializer's value when it finishes"),
        };
    }
    match init {
        LetInit::Branch => format!("{d} holds this branch's value after the branches join"),
        LetInit::Block => format!("{d} gets the block's value when the block ends"),
        LetInit::Loop => format!("{d} gets the loop's value when the loop ends"),
        LetInit::Expr => format!("{d} gets the initializer's value when it finishes"),
    }
}

fn mutable_receiver_call(f: &Function) -> String {
    let callee = styled_name_html(&f.name);
    if f.receiver_has_empty_args { format!("the call {callee}()") } else { format!("the call to {callee}") }
}

/// A phrase that starts a sentence: "The pattern comparison …" (CR16).
pub(crate) fn sentence_start(phrase: &str) -> String {
    phrase.strip_prefix("the ").map_or_else(|| phrase.to_owned(), |rest| format!("The {rest}"))
}

/* The Event dot is the destination of an arrow, we typically follow the following format: 
   ... from <Resource Owner 1>
 */

// `for (s, k) in names` (#1390): "the `.0` of each element of names",
// or "each element of v" for the whole element (`for &y in &v`).
pub fn element_part(element: &str, path: &str, collection: &str) -> String {
    if path.is_empty() {
        format!("{} of {}", element, collection)
    } else {
        format!("the `{}` of {} of {}", path, element, collection)
    }
}

pub fn aggregate_reference_return(direct: Option<(&String, &String)>, mutable: bool) -> String {
    let what = if mutable { "a mutable reference" } else { "a reference" };
    let reference = match direct {
        Some((target, through)) => format!("{what} to {}, reborrowed through {}", styled_name_html(target), styled_name_html(through)),
        None => what.to_owned(),
    };
    format!("If this operand reaches the returned value, the caller receives {reference}, not the resource it points to. The data it points to is not copied")
}

// A Copy-typed variable initialized by a call's result: `let n = v.len();`
// gets the value `len()` returns, not a copy of anything in the code. A
// tuple-struct or enum constructor (`Some(5)`, `None`) builds a value of
// that variant. `cast_to`: the call's result is cast (`v.len() as i32`).
//
// `inside`: the variable gets a value from inside what the call returns
// (`Some(m) = f()`, `f()?`): the call returns the Option / Result, not
// the variable's value. An unknown wrapper falls back to the neutral
// "bound to a copyable value".
// "a Some value" / "an Ok value" for a constructor's path (`Some`,
// `Shape::Circle`).
pub fn ctor_value_phrase(ctor: &str) -> String {
    let last = ctor.rsplit("::").next().unwrap_or(ctor);
    format!("{} {last} value", crate::facts::draw_model::transfers::article(last))
}

pub(crate) fn function_result_value(f: &Function) -> String {
    function_result(f, "value")
}

fn function_result_in_path(f: &Function, path: &[crate::facts::value_flow::ReturnPart]) -> String {
    function_result(f, held(path.is_empty() || !f.result_is_resource))
}

fn function_invocation(f: &Function) -> String {
    if f.inline_closure {
        f.name.clone()
    } else if let Some(written) = &f.written {
        styled_name_html(crate::facts::draw_model::operator_written(written).unwrap_or(written))
    } else {
        format!("{}()", styled_name_html(&f.name))
    }
}

/// "the value f() returns", or, with the callee as written (D17), "the
/// value returned by String::from": `noun` is what the call returns.
fn call_returns(f: &Function, noun: &str) -> String {
    match &f.written {
        // (D19: an overloaded operator's result is named by its expression,
        // `s1 + &s2`, not by the trait's method.)
        Some(written) if !f.inline_closure && crate::facts::draw_model::operator_written(written).is_some() => {
            let expression = styled_name_html(crate::facts::draw_model::operator_written(written).unwrap_or(written));
            if noun.contains(" inside ") { format!("{noun} that {expression} produces") } else { format!("the result of {expression}") }
        }
        Some(written) if !f.inline_closure && crate::facts::draw_model::macro_creates(written) => format!("{noun} created by {}", styled_name_html(written)),
        Some(written) if !f.inline_closure => format!("{noun} returned by {}", styled_name_html(written)),
        _ => format!("{noun} {} returns", function_invocation(f)),
    }
}

/// D19: the words naming a call's result in a sentence, "the result of
/// `s + "!"`" for an operator's (see `function_result`).
pub(crate) fn function_result_words(f: &Function) -> String {
    function_result(f, "value")
}

fn function_result(f: &Function, what: &str) -> String {
    // (D19: with the expression as written, single renderer, that is
    // what names the result: "the result of `s1 + &s2`".)
    if let Some(expression) = f.written.as_deref().and_then(crate::facts::draw_model::operator_written) {
        return format!("the result of {}", styled_name_html(expression));
    }
    if f.operator {
        let name = styled_name_html(&f.name);
        return format!("the result of the {name} expression");
    }
    match f.cast_to.as_deref() {
        Some(ty) => format!("{}, converted to {}", call_returns(f, "the value"), styled_name_html(ty)),
        None => call_returns(f, &format!("the {what}")),
    }
}

pub(crate) fn function_logo_title(f: &Function) -> String {
    if f.inline_closure { return f.name.clone(); }
    // (D19/D52: a call the student didn't write by name, by its construct:
    // "The indexing `s[0..i]`". Only the single renderer names one so.)
    if let Some(phrase) = &f.operator_phrase {
        let styled: String = phrase.split('`').enumerate().map(|(i, part)| if i % 2 == 1 { styled_name_html(part) } else { part.to_owned() }).collect();
        let mut chars = styled.chars();
        return chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default();
    }
    let name = styled_name_html(&f.name);
    if f.operator { format!("The {name} operator") } else { name }
}

// ─── Closure capture variants ────────────────────────────────────
//
// Used when the `to`/`is` of an event is a closure binding. Wording
// emphasizes that the move/borrow is happening because the closure
// captured the upvar, not because the user wrote an explicit `let
// y = x` / `let r = &x`.

/* Arrow messages: shows up when someone hovers over an arrow */

pub(crate) fn reference_slot_transfer(call: &str, source: &str, destination: &str, lender: Option<&str>) -> String {
    let call = styled_name_html(call);
    let source = styled_name_html(source);
    let destination = styled_name_html(destination);
    let into = lender.map_or_else(String::new, |name| format!(", which points into {},", styled_name_html(name)));
    format!("{call} puts the reference from {source}{into} in {destination}.")
}

/// In a `BorrowVia`'s `passed_on`, the `?` operator (`v.first()?`,
/// #1352), which passes the borrow on like `unwrap`.
pub const TRY_PASSES_ON: &str = "\u{1d}?";

// Appended to the "Immutable borrow from s to w" / "Mutable borrow
// from s to w" arrow title when `w` is the reference a call returned
// (`let w = first_word(&s);`, #171): says why, via the lifetimes in the
// callee's signature. With several lenders the signature ties the
// result to several arguments (`longest(&a, &b)`): the borrow checker
// can't know which one it points into, so all of them stay borrowed
// for as long as the result is used.
fn arrow_borrow_via_call_suffix(to_name: &String, func: &String, lenders: &[String], also_unnamed: bool, tie: &ArgTie, carrier: ViaCarrier, passed_on: &[String], option_ref: bool, pending: bool) -> String {
    let func_fmt = styled_name_html(func);
    let to_fmt = styled_name_html(to_name);
    if carrier == ViaCarrier::StoredBy {
        // `refs.push(&s)` (#392): `func` is the method.
        return format!(
            ", stored in {0} by {1}; {0} isn't a reference, but its value now holds one",
            to_fmt, func_fmt
        );
    }
    if carrier == ViaCarrier::StoredThrough {
        // `store_s(&mut r, &b)` (#1353): `func` is the call.
        return format!(": {0}'s signature lets it store this reference in {1}", func_fmt, to_fmt);
    }
    if carrier == ViaCarrier::Part {
        // `let (a, b) = &mut t;` (#1130): `func` is the part a points to.
        let whole = lenders.first().map_or(String::new(), |l| styled_name_html(l));
        return format!(
            ": {3}{0} points to {1}, but the borrow is of all of {2}, which stays borrowed while {0} is in use",
            to_fmt, func_fmt, whole, if pending { "once bound, " } else { "" }
        );
    }
    if let ViaCarrier::ReturnedClosure { mutable, through_ref } = carrier {
        // `let g = keep(|| s.len());` (#686): `func` is the call. The
        // closure may hold the borrow because it captured s, or got it
        // through a reference it captured (`|| r.len()`), so say only
        // that it borrows s.
        let how = if mutable { "mutably borrows" } else { "borrows" };
        return match lenders.first() {
            Some(l) if through_ref => format!(
                ": {0} holds the closure {1} returned, which {3} what {2} points to, so that data stays borrowed while {0} is in use",
                to_fmt, func_fmt, styled_name_html(l), how
            ),
            Some(l) => format!(
                ": {0} holds the closure {1} returned, which {3} {2}, so {2} stays borrowed while {0} is in use",
                to_fmt, func_fmt, styled_name_html(l), how
            ),
            None => String::new(),
        };
    }
    if carrier == ViaCarrier::PatternRef {
        // `Some(s)` on `pick(&a, &b)` (#1368): s points into the value
        // the returned reference points to, so it may point into
        // whatever that reference may.
        let head = format!(": {0} points into what the reference {1} returned points to", to_fmt, func_fmt);
        let names: Vec<String> = lenders.iter().map(|n| styled_name_html(n)).collect();
        return if !tie.tied.is_empty() {
            format!("{}; {}", head, signature_tie(&func_fmt, "that reference", to_name, &names, also_unnamed, tie))
        } else if names.len() >= 2 {
            format!("{}, so it may point into {}, and {} while {} is in use",
                head, either_word(names.len()), kept_words(&names, false), to_fmt)
        } else {
            head
        };
    }
    if let ViaCarrier::PatternBinding { from_call, moved, field_of } = carrier {
        // `Some(x)` on `third` / on `v.get(2)` (#391): x is the
        // reference stored in that value (copied, or moved for `&mut`).
        // With `field_of`, the binding is a struct `x` and the borrower
        // its reference field `x.part` (#692).
        let how = if moved { "moved" } else { "copied" };
        let bound = to_name.rsplit_once('.').map_or(to_name.as_str(), |(b, _)| b);
        let head = match (field_of, from_call) {
            (false, true) => format!(": {0} is a reference {1} out of the value {2} returned", to_fmt, how, func_fmt),
            (false, false) => format!(": {0} is a reference {1} out of {2}", to_fmt, how, func_fmt),
            (true, true) => format!(": {0} is a reference that came with the value {1} returned, {2} into {3}", to_fmt, func_fmt, how, styled_name_html(&bound.to_owned())),
            (true, false) => format!(": {0} is a reference that came with the value {1} out of {2} into {3}", to_fmt, how, func_fmt, styled_name_html(&bound.to_owned())),
        };
        // Several lenders, or a signature that also ties the value to
        // an argument with no column: rustc's lifetimes let the
        // reference point into any of them (#681).
        // `tie` is set only when every reference in the value has the
        // lifetime it describes.
        let names: Vec<String> = lenders.iter().map(|n| styled_name_html(n)).collect();
        let tied = !tie.tied.is_empty();
        return if tied && (names.len() >= 2 || tie.tied.len() >= 2 || also_unnamed) {
            format!("{}; {}", head, signature_tie(&func_fmt, "that value", to_name, &names, also_unnamed, tie))
        } else if names.len() < 2 {
            head
        } else if from_call {
            format!("{}, so it may point into {}, and {} while {} is in use",
                head, either_word(names.len()), kept_words(&names, false), to_fmt)
        } else {
            format!("{}; {} borrows from {}, so it may point into {}, and {} while {} is in use",
                head, func_fmt, join_names(&names), either_word(names.len()), kept_words(&names, false), to_fmt)
        };
    }
    // A value that isn't a reference (`let it = v.iter();`) or a
    // struct with a reference field can carry the borrow too (#336).
    let may_be_none = tie.enum_holds_reference.map_or_else(
        || option_ref && (!tie.constructs_variant || !passed_on.is_empty()), |holds| !holds);
    let (noun, not_ref) = match carrier {
        ViaCarrier::Reference => ("reference", String::new()),
        ViaCarrier::Value if may_be_none => ("value", format!("; {to_fmt}'s value can hold a reference ({to_fmt} isn't a reference itself)")),
        ViaCarrier::Value => ("value", format!("; {0} isn't a reference, but its value holds one", to_fmt)),
        ViaCarrier::StructField | ViaCarrier::TupleField if may_be_none =>
            (if carrier == ViaCarrier::StructField { "struct" } else { "tuple" },
                format!("; {to_fmt}'s value can hold a reference ({to_fmt} isn't a reference itself)")),
        ViaCarrier::StructField => ("struct", String::new()),
        ViaCarrier::TupleField => ("tuple", String::new()),
        ViaCarrier::StoredBy | ViaCarrier::PatternBinding { .. } | ViaCarrier::PatternRef | ViaCarrier::ReturnedClosure { .. } | ViaCarrier::Part | ViaCarrier::StoredThrough => unreachable!(),
    };
    // A value can hold borrows of several of them at once (`map` over
    // `v.iter()` with a closure that borrows `extra`).
    let names: Vec<String> = lenders.iter().map(|n| styled_name_html(n)).collect();
    // `Some(Pair { l: &s, r: &t })` / `Some([&s, &t])`: the one argument
    // holds every borrow itself; the signature merges nothing.
    if tie.holds_all && names.len() >= 2 && !also_unnamed && tie.unnamed == 0 {
        return format!(
            ": {0} holds the borrows its argument holds: {1}, and {2} while {0} is in use{3}",
            to_fmt, join_names(&names), kept_words(&names, false), not_ref
        );
    }
    // `w.last_mut().unwrap()` (#1266): the borrow is `last_mut`'s, whose
    // result (an `Option`) isn't what `xw` holds; `unwrap` passes it on.
    let (what, passed) = match passed_on {
        [] => (format!("the {} it returns", noun), String::new()),
        fs => {
            let names: Vec<String> = fs.iter().map(|f| if f == TRY_PASSES_ON { "the `?`".to_owned() } else { styled_name_html(f) }).collect();
            ("the value it returns".to_owned(), format!("; {} {} the borrow on", join_names(&names), if fs.len() == 1 { "passes" } else { "pass" }))
        }
    };
    format!(": {}{}{}", signature_tie(&func_fmt, &what, to_name, &names, also_unnamed, tie), passed, not_ref)
}

/// `a and b` / `a, b, and c`.
fn join_names(items: &[String]) -> String {
    match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        2 => format!("{} and {}", items[0], items[1]),
        n => format!("{}, and {}", items[..n - 1].join(", "), items[n - 1]),
    }
}

fn either_word(n: usize) -> &'static str {
    if n == 2 { "either" } else { "any of them" }
}

/// `both stay borrowed` / `all of them stay borrowed`, or the names
/// when some of the tied arguments have no column.
fn kept_words(names: &[String], unnamed: bool) -> String {
    match (names.len(), unnamed) {
        (2, false) => "both stay borrowed".to_owned(),
        (_, false) => "all of them stay borrowed".to_owned(),
        (_, true) => format!("{} stay borrowed", join_names(names)),
    }
}

/// Which of the call's arguments the signature
/// ties its result to, and what that means for `to_name` when the
/// result borrows from several variables (`names`, already styled).
fn signature_tie(func_fmt: &str, what: &str, to_name: &String, names: &[String], also_unnamed: bool, tie: &ArgTie) -> String {
    let join = join_names;
    fn ordinal(i: usize) -> String {
        const NAMES: [&str; 10] = ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"];
        NAMES.get(i).map(|s| s.to_string()).unwrap_or_else(|| format!("{}th", i + 1))
    }
    fn count_word(n: usize) -> String {
        const NAMES: [&str; 10] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
        NAMES.get(n).map(|s| s.to_string()).unwrap_or_else(|| n.to_string())
    }
    // Which arguments the result's lifetime is the same as. A position
    // in `tie.stored_in` is tied only through the references stored in
    // that argument, not the argument itself (#1084).
    let first_arg = usize::from(tie.receiver);
    let n_args = tie.total.saturating_sub(first_arg);
    let positions = |set: &[usize], receiver: &str| -> Option<String> {
        let recv_tied = tie.receiver && set.contains(&0);
        let args: Vec<usize> = set.iter().filter(|&&i| i >= first_arg).map(|i| i - first_arg).collect();
        let arg_part = if args.is_empty() {
            None
        } else if args.len() == n_args && n_args == 1 {
            Some("its argument".to_owned())
        } else if args.len() == n_args && !recv_tied {
            Some(match n_args {
                2 => "both arguments".to_owned(),
                n => format!("all {} arguments", count_word(n)),
            })
        } else if args.len() == 1 {
            Some(format!("its {} argument", ordinal(args[0])))
        } else {
            let ords: Vec<String> = args.iter().map(|&i| ordinal(i)).collect();
            Some(format!("its {} arguments", join(&ords)))
        };
        match (recv_tied, arg_part) {
            (true, Some(a)) => Some(format!("{receiver} and {a}")),
            (true, None) => Some(receiver.to_owned()),
            (false, a) => a,
        }
    };
    let direct: Vec<usize> = tie.tied.iter().copied().filter(|i| !tie.stored_in.iter().any(|st| st.index == *i)).collect();
    // `the references stored in rows` (`&rows`; `... in a and b` for
    // several), `t` (`&t` with `t` a reference), or the argument's
    // position when it isn't a variable.
    let receiver = if tie.receiver_is_ref { "the reference passed as its receiver" } else { "the references carried by its receiver" };
    let mut parts: Vec<String> = positions(&direct, receiver).into_iter().collect();
    let holders: Vec<String> = tie.stored_in.iter()
        .filter(|st| !st.referent_is_ref)
        .filter_map(|st| st.name.as_deref().map(styled_name_html))
        .collect();
    let mut holders_said = false;
    for st in &tie.stored_in {
        let pos = || positions(&[st.index], "the value it was called on").unwrap_or_else(|| "its argument".to_owned());
        parts.push(match (&st.name, st.referent_is_ref) {
            (Some(n), true) => styled_name_html(n),
            (Some(_), false) if holders_said => continue,
            (Some(_), false) => {
                holders_said = true;
                format!("the references stored in {}", join(&holders))
            }
            (None, true) => format!("the reference {} points to", pos()),
            (None, false) => format!("the references stored in {}", pos()),
        });
    }
    let mut tied = if parts.is_empty() { "its arguments".to_owned() } else { join(&parts) };
    let tied_count = tie.tied.len().max(1);
    if tie.unnamed > 0 && tied_count >= 2 {
        tied.push_str(&match (tie.unnamed, tied_count) {
            (1, 2) => " (the other is a value with no column here)".to_owned(),
            (1, _) => " (one of them is a value with no column here)".to_owned(),
            (k, _) => format!(" ({} of them are values with no column here)", count_word(k)),
        });
    }
    let to_fmt = styled_name_html(to_name);
    let unnamed_slots = tie.unnamed.max(usize::from(also_unnamed));
    let tail = if names.len() >= 2 {
        let kept = kept_words(names, unnamed_slots > 0);
        if let Some((source, kind, either_input)) = &tie.reference_source {
            let origin = styled_name_html(source);
            let reference = kind.map_or_else(|| format!("the reference returned by {origin}"),
                |k| format!("a {k} reborrow of the reference returned by {origin}"));
            let flow = if *either_input { format!(" The code in {origin} has return paths from both inputs.") } else { String::new() };
            format!(". {func_fmt} receives {reference}.{flow} At the caller, {kept} while {to_fmt} is in use")
        } else if tie.returns_alternatives {
            let inputs = if tie.tied.len() == 2 { "both tied inputs" } else { "all the tied inputs" };
            format!(". The code in {func_fmt} has return paths from {inputs}. At the caller, {kept} while {to_fmt} is in use")
        } else if let Some(lender) = &tie.proven_lender {
            let lender = styled_name_html(lender);
            format!(". At the caller, {kept} while {to_fmt} is in use. The reference {func_fmt} returns points into {lender}.")
        } else if !tie.variant_lenders.is_empty() {
            let cases = tie.variant_lenders.iter().map(|(variant, lender)| {
                format!("If {func_fmt} returns {}, its result contains a reference into {}.",
                    styled_name_html(variant), styled_name_html(lender))
            }).collect::<Vec<_>>().join(" ");
            format!(". {cases} At the caller, {kept} while {to_fmt} is in use")
        } else {
            format!(". At the caller, {kept} while {to_fmt} is in use")
        }
    } else if names.len() == 1 && (tied_count >= 2 || also_unnamed) {
        format!(", so {} stays borrowed while {} is in use", names[0], to_fmt)
    } else {
        String::new()
    };
    if tie.via_outlives {
        // `fn shorten<'a, 'b>(x: &'a str, _y: &'b str) -> &'b str where
        // 'a: 'b`: x's lifetime isn't the result's, but outlives it (#1125).
        return format!("{0}'s signature lets {1} point into {2} (a lifetime bound like `'a: 'b` lets a longer-lived reference stand in for a shorter one){3}", func_fmt, what, tied, tail);
    }
    format!("{0}'s signature gives {1} the same lifetime as {2}{3}", func_fmt, what, tied, tail)
}

// The end of a borrow whose lender has no column but is known to be
// Call dot for a `&self` method whose receiver has interior mutability
// (`Cell`, `RefCell`, `Mutex`, atomics, `Rc<RefCell<T>>`; #203). At
// compile time this is an ordinary shared borrow: the borrow checker has
// no special case for these types (they're built on `UnsafeCell`).
// What's different is that the value inside can change through it, so
// "reads from" would be false for `c.set(2)`. For `RefCell::borrow_mut`
// the exclusivity a `&mut` would give is checked at runtime instead.
// bkfix3: `RefCell::borrow` gets a `Ref` that only reads, also checked at
// run time; a callee that only reads (`InteriorAccess::ReadOnly`) never
// gets here.
pub fn fn_dot_shared_borrow_interior_mut(fn_name: &String, my_name: &String, access: InteriorAccess) -> String {
    let f = styled_name_html(fn_name);
    let x = styled_name_html(my_name);
    match access {
        InteriorAccess::RefCellBorrowMut => format!(
            "{0} borrows {1} immutably (a shared borrow); exclusive access to its contents is checked at runtime (a second {0} while this one is live would panic)",
            f, x
        ),
        InteriorAccess::RefCellBorrow => format!(
            "{0} borrows {1} immutably (a shared borrow) and returns a {2} that can only read its contents; a {3} of {1} while that {2} is live would panic (checked at runtime)",
            f, x, styled_name_html("Ref"), styled_name_html("borrow_mut")
        ),
        _ => format!(
            "{0} borrows {1} immutably (a shared borrow); {1} has interior mutability, so its contents can change even through a shared borrow",
            f, x
        ),
    }
}

// Call dot for a `&self` method called through a shared reference to a
// value with interior mutability (`r.set(2)` with `r: &Cell<i32>`,
// `r.borrow_mut()` with `r: &RefCell<T>`; #1149). "reads from r" would be
// false: the call can change what r points to. A callee that only reads
// (`Cell::get`) never gets here (bkfix3).
pub(crate) fn fn_dot_shared_ref_interior_mut_clauses(fn_name: &String, my_name: &String, access: InteriorAccess) -> Vec<crate::svg_generator::svg_frontend::statement::Clause> {
    use crate::svg_generator::svg_frontend::statement::Clause;
    let f = styled_name_html(fn_name);
    let r = styled_name_html(my_name);
    match access {
        InteriorAccess::RefCellBorrowMut => vec![
            Clause::new(format!("{f} takes a shared borrow through {r}.")),
            Clause::new(format!("Exclusive access to its contents is checked at runtime (a second {f} while this one is live would panic)")),
        ],
        InteriorAccess::RefCellBorrow => vec![
            Clause::new(format!("{f} takes a shared borrow through {r}.")),
            Clause::new(format!("It returns a {0} that can only read the contents; a {1} while that {0} is live would panic", styled_name_html("Ref"), styled_name_html("borrow_mut"))),
        ],
        _ => vec![
            Clause::new(format!("{f} takes a shared borrow through {r}.")),
            Clause::new("The borrowed value has interior mutability, so its contents can change"),
        ],
    }
}

pub fn fn_dot_shared_ref_interior_mut(fn_name: &String, my_name: &String, access: InteriorAccess) -> String {
    crate::svg_generator::svg_frontend::statement::render_clauses(&fn_dot_shared_ref_interior_mut_clauses(fn_name, my_name, access))
}

/* State messages: shows up on the vertical lines for every value/reference */

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArmKind { Conditional, Match }

/// How the tooltips name an arm: "if" / "else" / "if let" for an `if`,
/// the pattern for a `match` arm. `label` is the arm's label (see
/// `BranchType`).
fn arm_name_html(label: &str, kind: ArmKind) -> String {
    if kind == ArmKind::Match { return styled_name_html(label); }
    let name = match label {
        "If" => "if".to_owned(),
        "Else" => "else".to_owned(),
        l if l == IF_LET_ARM => "if let".to_owned(),
        l => l.to_owned(),
    };
    styled_name_html(&name)
}

/// A dashed arm stretch that has no other arm's code to underline.
pub(crate) fn state_inactive_arm_unlit(label: &str, kind: ArmKind) -> String {
    if let Some(case) = crate::svg_generator::data::no_else_case(label) { let case = case_code(case, &styled_name_html); return format!("This segment is for the path where {case}."); }
    if kind == ArmKind::Match && matches!(label, "If" | "Else" | IF_LET_ARM) {
        return format!("This segment is for the {} arm.", arm_name_html(label, kind));
    }
    format!("This segment is for the {} branch.", arm_name_html(label, kind))
}

fn format_arm_path(labels: &str, name: impl Fn(&str) -> String, written: (&str, &str), case: (&str, &str), skipped: (&str, &str)) -> String {
    let mut out = String::new();
    for part in no_else_parts(labels) {
        let (first, next, body) = match part {
            PathPart::Written(segs) => (written.0, written.1, segs.iter().map(|s| name(s)).collect::<Vec<_>>().join(" / ")),
            // (A literal condition's path is said by what happens on it,
            // never "If the if body is skipped".)
            PathPart::Case(c) if c == crate::svg_generator::data::SKIPPED_BODY_CASE => (skipped.0, skipped.1, c),
            PathPart::Case(c) => (case.0, case.1, case_code(&c, &name)),
        };
        if out.is_empty() { out = first.replace("{}", &body); } else { out += &next.replace("{}", &body); }
    }
    out
}

/// D71.3: "On the X path" for an arm's label (`labels` joined by " / ",
/// each rendered by `name`), and for the path of an `if` with no `else`.
pub fn on_arm_path(labels: &str, name: impl Fn(&str) -> String) -> String {
    format_arm_path(labels, name, ("On the {} path", ", on the {} path"), ("If {}", ", if {}"), ("On the path where {}", ", on the path where {}"))
}

/// D71.3: "the X path" inside a sentence ("on the X path").
pub fn the_arm_path(labels: &str, name: impl Fn(&str) -> String) -> String {
    format_arm_path(labels, name, ("the {} path", ", then the {} path"), ("the path where {}", " where {}"), ("the path where {}", ", then the path where {}"))
}

/// Code in a compiler-sourced condition label. The label stays plain in
/// the model so the contract reads the same expression as the sentence.
fn case_code(case: &str, name: &impl Fn(&str) -> String) -> String {
    case.split('`').enumerate().map(|(i, p)| if i % 2 == 1 { name(p) } else { p.to_owned() }).collect()
}

/// One run of a path's labels: written arm labels or the implicit-else
/// paths between them, said as a clause.
enum PathPart { Written(Vec<String>), Case(String) }

/// `labels` (joined by " / ") as runs of written labels and of
/// implicit-else labels (`data::no_else_case`). A run of several
/// implicit-else labels, nested `if`s without `else`, is one clause:
/// "both conditions are false", "neither pattern matches".
fn no_else_parts(labels: &str) -> Vec<PathPart> {
    use crate::svg_generator::data::{no_else_case, NO_ELSE_ARM, NO_ELSE_LET_ARM};
    fn case(run: &[&str]) -> String {
        if run.iter().any(|l| {
            l.starts_with("condition false: ")
                || l.starts_with("condition true: ")
                || *l == crate::svg_generator::data::LET_ELSE_MATCH_ARM
        }) {
            // (sp2: a run with a `let … else` whose pattern matches beside
            // other patterns, nested: each pattern by its place, outermost
            // first, "the first pattern doesn't match and the second
            // pattern matches".)
            let pattern = |l: &str| l == NO_ELSE_LET_ARM || l == crate::svg_generator::data::LET_ELSE_MATCH_ARM;
            let numbered = run.iter().filter(|l| pattern(l)).count() > 1;
            let ordinals = ["first", "second", "third", "fourth", "fifth"];
            let mut k = 0;
            return run.iter().filter_map(|l| {
                let case = no_else_case(l)?;
                if numbered && pattern(l) {
                    let ord = ordinals.get(k).copied();
                    k += 1;
                    if let Some(ord) = ord { return Some(case.replacen("the pattern", &format!("the {ord} pattern"), 1)); }
                }
                Some(case.to_owned())
            }).collect::<Vec<_>>().join(" and ");
        }
        let conds = run.iter().filter(|l| **l == NO_ELSE_ARM).count();
        let pats = run.iter().filter(|l| **l == NO_ELSE_LET_ARM).count();
        let cond = match conds { 0 => None, 1 => Some("the condition is false".to_owned()), 2 => Some("both conditions are false".to_owned()), n => Some(format!("all {n} conditions are false")) };
        let pat = match pats { 0 => None, 1 => Some("the pattern doesn't match".to_owned()), 2 => Some("neither pattern matches".to_owned()), _ => Some("none of the patterns match".to_owned()) };
        match (cond, pat) {
            (Some(c), Some(p)) => format!("{c} and {p}"),
            (Some(c), None) => c,
            (None, Some(p)) => p,
            (None, None) => no_else_case(run[0]).unwrap_or_default().to_owned(),
        }
    }
    let mut parts = Vec::new();
    // A division operator within the condition's code span is not a
    // separator between path components.
    let mut segs = Vec::new();
    let mut start = 0;
    let mut code = false;
    for (i, c) in labels.char_indices() {
        if c == '`' { code = !code; }
        if !code && labels[i..].starts_with(" / ") {
            segs.push(&labels[start..i]);
            start = i + 3;
        }
    }
    segs.push(&labels[start..]);
    let mut i = 0;
    while i < segs.len() {
        let implicit = no_else_case(segs[i]).is_some();
        let j = (i..segs.len()).find(|&j| no_else_case(segs[j]).is_some() != implicit).unwrap_or(segs.len());
        parts.push(if implicit { PathPart::Case(case(&segs[i..j])) } else { PathPart::Written(segs[i..j].iter().map(|s| (*s).to_owned()).collect()) });
        i = j;
    }
    parts
}

// FullPrivilege but the owner is a Copy type (i32 etc.), so the
// "owner of the resource" framing doesn't fit — primitives are
// values, not heap-backed resources. Used for the timeline-stripe
// tooltip and the vertical lifeline.
// A non-Copy owner with nothing to drop: also a value, not a resource (#484).
// The line of a struct some of whose fields were moved out (#1157):
// it can't be used as a whole any more, only the fields still in it.
// `maybe`: on some paths through a conditional above only; Rust still
// rejects using the struct as a whole after it.

/// Names for a list of places; `None`: a temporary 2.x draws no column for.
pub(crate) fn place_list(names: &[Option<String>], conj: &str) -> String {
    let fmt: Vec<String> = names.iter().map(|n| n.clone().unwrap_or_else(|| "a temporary value".to_owned())).collect();
    match fmt.as_slice() {
        [init @ .., last] if !init.is_empty() => format!("{} {conj} {last}", init.join(", ")),
        _ => fmt.concat(),
    }
}

/// A holder that isn't a reference keeps a shared reference, stored by
/// `method` when known, and through it the `kind` borrow of `place` (HTML).
pub(crate) fn stored_shared_reference(method: Option<&str>, h: &str, kind: &str, place: &str) -> String {
    let start = match method {
        Some(f) => format!("{} stores a shared reference in {h}", styled_name_html(f)),
        None => format!("{h} holds a shared reference"),
    };
    format!("{start} ({h} isn't a reference itself). While that reference is in use, the borrow checker keeps the {kind} borrow of {place} live")
}

pub(crate) fn pair_permissions(shared: usize) -> &'static str {
    if shared == 0 {
        "In each pair, the first reference is shared and the second is mutable"
    } else {
        "In each pair, the first reference is mutable and the second is shared"
    }
}

pub(crate) fn projected_place_html(place: &crate::facts::ProjectedPlace) -> String {
    projected_steps_html(&place.base, &place.steps)
}

fn projected_steps_html(base: &str, steps: &[crate::facts::PlaceStep]) -> String {
    use crate::facts::PlaceStep;
    let mut shown = styled_name_html(base);
    for step in steps {
        shown = match step {
            PlaceStep::Deref => format!("what {shown} points to"),
            PlaceStep::Element => format!("an element of {shown}"),
            PlaceStep::Subslice => format!("a slice of {shown}"),
            PlaceStep::Payload => format!("the value inside {shown}"),
            PlaceStep::Field(field) => format!("the `.{0}` of {shown}", escape_tooltip_name(field)),
        };
    }
    shown
}

/// The holder named, in `event_dot_reacquire_still_borrowed`, for a
/// borrow only a `for` loop's iterator holds (#900). Not a variable, so
/// not styled as one.
pub const LOOP_ITERATOR_HOLDER: &str = "the `for` loop's iterator";

// ── Conditional join-point messages ────────────────────────────────
//
// Tooltip on the per-variable merge dot at the bottom of an `if` /
// `match` / `if let`. Says what happened to the variable across the
// branches, so the reader doesn't have to scan each branch's history
// to figure out whether the resource is still owned. Wording follows
// Rust's actual rule: "moved in any branch above" → unusable here,
// no matter how many branches actually moved it. Resource ownership
// at the join is binary (owned vs. not), and the messaging tracks
// that, not the raw count.

// ── Maybe-initialized `let x;` locals (#244) ──────────────────────
//
// `let mut s; if c { s = String::from("a"); }`: after the `if`, s holds
// a value on the path that assigned it and none on the other. rustc
// rejects any read of s there (E0381, "possibly-uninitialized"), and
// keeps a runtime drop flag for it, like for a maybe-moved variable: s's
// next assignment, or else its scope end, drops the old value only if
// there is one. The wording mirrors the maybe-moved messages above.

// ── Temporaries a `let` extends through a branch (#1397) ─────────
//
// `let r = if c { &String::from("x") } else { &s };`: Rust extends the
// String temporary the if branch borrows to the end of the enclosing
// block (since 1.79), but only that path makes it, so a drop flag
// decides whether it is dropped there. Drawn like a `let x;` assigned in
// that branch only (#244). `made_at`: the line the branch makes it on.

// ── `let x;` locals assigned in a loop (#786) ─────────────────────
//
// `let mut s; for … { s = String::from("x"); }`: the first time round,
// the assignment initializes s; later times round, it first drops the
// String an earlier iteration assigned, if s still holds it. After the
// loop s holds a value only if the loop assigned it (a `while` / `for`
// may not run at all, a `break` may come first): rustc rejects a read
// there (E0381), and a drop flag decides what's dropped.

// Extra text for a column label: for a subscript (`s₂`), a variable
// that shadows an earlier one of the same name (`let s` while the first
// `s` is in scope, see `binding_name`); for a column of a variable whose
// same-named variables in separate scopes are a different kind of value
// and have columns of their own (#598), that it is a different variable
// from those. Empty for any other name.
pub fn shadowed_name_note(name: &String, note: Option<&crate::svg_generator::data::ShadowNote>) -> String {
    let Some(note) = note else { return String::new() };
    let mut out = String::new();
    // nfix1 (F2): declarations of differing mutability, each named.
    let mixed = mixed_mutability_words(&note.mutability);
    if let (Some((base, _)), Some(shadowed)) = (crate::expr_visitor_utils::split_numbered_name(name), &note.shadows) {
        let base = String::from(crate::expr_visitor_utils::written_name(base));
        let declared = match note.lines.as_slice() {
            _ if !mixed.is_empty() => format!(
                "a column for distinct variables named {}, declared {mixed} (in different branches or blocks, so only one exists at a time)",
                styled_name_html(&base)),
            [one] => format!("a new variable named {}, declared on line {}", styled_name_html(&base), one),
            many => {
                let (last, init) = many.split_last().unwrap();
                let init: Vec<String> = init.iter().map(|l| l.to_string()).collect();
                format!(
                    "a column for distinct variables named {}, declared on lines {} and {} (in different branches or blocks, so only one exists at a time)",
                    styled_name_html(&base), init.join(", "), last
                )
            }
        };
        out += &format!(". {0} shadows {1}: it is {2}", styled_name_html(name), styled_name_html(shadowed), declared);
    } else if !mixed.is_empty() {
        out += &format!(". Declared {mixed} (in different branches or blocks, so only one exists at a time)");
    }
    if let Some((last, init)) = note.apart_from.split_last() {
        // (txfix18 C026: each line is a declaration of its own variable,
        // `if let Some(z) = a` and `let z = 3`: "the z declared on lines 4
        // and 9" would make them one.)
        let (lines, which) = if init.is_empty() {
            (format!("line {}", last), "the")
        } else {
            let init: Vec<String> = init.iter().map(|l| l.to_string()).collect();
            (format!("lines {} and {}", init.join(", "), last), "each")
        };
        out += &format!(
            ". A different variable from {which} {0} declared on {1} (separate scopes, so only one exists at a time)",
            styled_name_html(name), lines
        );
    }
    out
}

/// nfix1 (F2): "immutable on line 5 and mutable on line 9", for a column
/// whose declarations differ in mutability (`ShadowNote::mutability`).
/// Empty when they don't.
pub fn mixed_mutability_words(declarations: &[(usize, bool)]) -> String {
    if !declarations.iter().any(|&(_, m)| m != declarations[0].1) { return String::new(); }
    let lines = |mutable: bool| -> Vec<String> {
        let mut ls: Vec<usize> = declarations.iter().filter(|&&(_, m)| m == mutable).map(|&(l, _)| l).collect();
        ls.sort_unstable();
        ls.dedup();
        ls.iter().map(|l| l.to_string()).collect()
    };
    let group = |mutable: bool| {
        let ls = lines(mutable);
        let word = if mutable { "mutable" } else { "immutable" };
        match ls.split_last() {
            Some((last, [])) => format!("{word} on line {last}"),
            Some((last, init)) => format!("{word} on lines {} and {last}", init.join(", ")),
            None => String::new(),
        }
    };
    let first_mutable = declarations.iter().min_by_key(|&&(l, _)| l).is_some_and(|&(_, m)| m);
    let (a, b) = (group(first_mutable), group(!first_mutable));
    let comma = if lines(first_mutable).len() > 1 { "," } else { "" };
    format!("{a}{comma} and {b}")
}

// ── A new reference assigned by a failing condition (#603) ─────────
//
// `if let Some(_n) = y && { r = &s; r.len() > 3 } { … } else { … }`:
// when the condition assigns `&s` to `r` and then turns out false, the
// else branch (or the path that skips the body, or a later arm after a
// failed guard) runs after that assignment; when it fails before it,
// `r` still points to `t`. Which one happened is decided at run time, so
// the borrow checker treats both `s` and `t` as borrowed while `r` is
// live there (an `ExternalEvent::OrAltBorrow` with `chain`). `sources`
// is [s, t]: the new lender, then the old one.

// ── Several `break`s that carry a value (#561) ─────────────────────
//
// `let r = loop { if c { break a; } else { break b; } };`: every
// `break` value is paired with `r` where the loop ends, but only the
// `break` that ended the loop ran. `brk` is that `break` as written
// (`break a`), `None` when it is too long to quote.

fn quoted_break(brk: &Option<String>) -> String {
    match brk {
        Some(b) => styled_name_html(b),
        None => "the break that carries it".to_owned(),
    }
}

/// What ended: "loop" or "block" (a labeled block, #1134).
fn alt_noun(alt: &crate::svg_generator::data::BreakAlt) -> &'static str {
    match alt.end {
        crate::svg_generator::data::AltEnd::Loop => "loop",
        _ => "block",
    }
}

/// How it ended: the `break` as written, or a labeled block's last
/// expression (#1134).
fn alt_how(alt: &crate::svg_generator::data::BreakAlt) -> String {
    match (alt.end, &alt.brk) {
        (crate::svg_generator::data::AltEnd::BlockTail, Some(t)) => format!("its last expression, {}", styled_name_html(t)),
        (crate::svg_generator::data::AltEnd::BlockTail, None) => "its last expression".to_owned(),
        _ => quoted_break(&alt.brk),
    }
}

/// Appended to the source's dot and to the arrow: the copy or move
/// happened only if this `break` ended the loop.
pub fn skipped_break_alt(alt: &crate::svg_generator::data::BreakAlt) -> Option<String> {
    (alt.runtime == AltRuntime::Skipped)
        .then(|| format!("At runtime, the {} skips {}", alt_noun(alt), alt_how(alt)))
}

pub fn break_alt_if_suffix(alt: &crate::svg_generator::data::BreakAlt) -> String {
    match alt.runtime {
        AltRuntime::Selected => format!(", when the {} ends with {}", alt_noun(alt), alt_how(alt)),
        AltRuntime::Skipped => format!(". This exit is skipped at runtime"),
        AltRuntime::Possible => format!(", if the {} ended with {}", alt_noun(alt), alt_how(alt)),
    }
}

/// The lender's dot when a `break` borrows from it for the receiver
/// (`break &e`, or `break rb` reborrowing a `&mut`, #657): the borrow
/// was made only if this `break` ended the loop. The qualifier goes on
/// the borrow, before what it means for the lender ("; rb can't be
/// used while the borrow is live"): rustc rejects that use while the
/// receiver is live whichever `break` ran.
pub fn with_break_alt_lend(title: &str, alt: &crate::svg_generator::data::BreakAlt) -> String {
    if let Some(skipped) = skipped_break_alt(alt) { return skipped; }
    let suffix = break_alt_if_suffix(alt);
    // The clauses' "; ", not the end of an escaped entity (`&gt; `)
    // in a styled name.
    let is_entity = |i: usize| title[..i].rfind('&')
        .is_some_and(|a| title[a + 1..i].chars().all(|c| c.is_ascii_alphanumeric() || c == '#'));
    match title.match_indices("; ").map(|(i, _)| i).find(|&i| !is_entity(i)) {
        Some(i) => format!("{}{suffix}{}", &title[..i], &title[i..]),
        None => format!("{title}{suffix}"),
    }
}

/// A closure's unique capture (MIR `MutBorrowKind::ClosureCapture`). `referent`
/// is the captured place's label when it is a deref (`*r`): rustc's capture
/// analysis says `r[Deref] -> Mutable` and the closure is built from `&mut
/// (*r)`, so the closure mutably reborrows what r points to (maintainer
/// decision 12-13: no "unique immutable borrow of r" for it). Otherwise the
/// capture is of a non-reference place holding a `&mut` (`h[] ->
/// UniqueImmutable` for `|| *h.r += 1`), which rustc does borrow uniquely
/// and immutably (E0506 on `h = …`).
pub fn unique_closure_capture(from: &ResourceTy, to: &ResourceTy, referent: Option<&str>) -> String {
    let closure = styled_name_html(&to.name());
    if let Some(referent) = referent { return closure_reborrows_referent(&closure, referent); }
    let reference = styled_name_html(&from.name());
    format!("{closure} captures {reference} by unique immutable borrow. The closure can write through {reference}, and other code cannot use {reference} while the capture is live")
}

/// Maintainer decision (12-13), closure capture wording: a closure that
/// writes through a `&mut` binding `r` it captures by reference mutably
/// reborrows `*r` (MIR `&mut (*r)`, `r[Deref] -> Mutable`); rustc rejects
/// reading, borrowing or moving `r` while the closure is live (E0501 "previous
/// closure requires unique access", E0505). `closure` is HTML; `referent` is
/// the captured place's label (`*r`).
pub fn closure_reborrows_referent(closure: &str, referent: &str) -> String {
    let reference = referent.strip_prefix('*').unwrap_or(referent);
    let (deref, r) = (styled_name_html(&format!("*{reference}")), styled_name_html(reference));
    format!("{closure} mutably reborrows {deref} (the value {r} points to); {r} can't be used until this reborrow ends")
}

/* Arrow titles, and the other tooltip prose the renderers used to build
 * inline. The renderers (`data.rs`, `timeline_panel.rs`) choose
 * geometry; the words live here, so every message can be checked
 * against Rust's semantics in one file. */

// set style for code string
pub(crate) static SPAN_BEGIN : &'static str = "&lt;span style=&quot;font-family: 'Source Code Pro', Consolas, 'Ubuntu Mono', Menlo, 'DejaVu Sans Mono', monospace, monospace !important;&quot;&gt;";
pub(crate) static SPAN_END : &'static str = "&lt;/span&gt;";

/// A name in code font for a tooltip, escaped (see `escape_tooltip_name`).
/// Structured place/value phrases render via `PlacePhrase::to_html` instead.
pub fn styled_name_html(name: &str) -> String {
    code_html(name)
}

pub(crate) fn code_html(name: &str) -> String {
    SPAN_BEGIN.to_string() + &escape_tooltip_name(name) + SPAN_END
}

/// Whether `r` is a function (a call's result comes from it).
fn is_fn_rap(r: &ResourceTy) -> bool {
    r.extract_rap().is_some_and(|rap| rap.is_fn())
}

pub fn arrow_title(e: &crate::svg_generator::data::GivenArrow) -> String {
    use crate::svg_generator::data::GivenArrow;
    match e {
        GivenArrow::Copy{ is_partial, from, to, closure_value, .. } => {
            if *is_partial { String::from("Partial copy") }
            // `let g = keep(|| s.len());`: the call returns the closure
            // (#686); nothing is captured from `keep`.
            else if to.is_closure() && is_fn_rap(from) { String::from("Closure returned") }
            else if to.is_closure() && !*closure_value { String::from("Closure capture (copy)") }
            else { String::from("Copy") }
        },
        // Move/StaticBorrow/MutableBorrow into a closure binding are
        // closure captures — the renderer's `from … to …` template
        // (in render_arrow, via `arrow_full_title`) reads e.g. "Closure capture (move)" as
        // "Closure capture (move) from s to f", which scans more
        // clearly than a bare "Move" arrow into a closure.
        GivenArrow::Move{ is_partial, from, to, closure_value, .. } => {
            if *is_partial { String::from("Partial move") }
            else if to.is_closure() && is_fn_rap(from) { String::from("Closure returned") }
            else if to.is_closure() && !*closure_value { String::from("Closure capture (move)") }
            else { String::from("Move") }
        },
        GivenArrow::StaticBorrow{ is_partial, is_reborrow, to, via, .. } => {
            if *is_partial { String::from("Partial immutable borrow") }
            // A closure capturing `*r` through a reference r (#277).
            // A closure a call returned keeps the borrow (#686); its
            // suffix says why (`arrow_borrow_via_call_suffix`).
            else if to.is_closure() && *is_reborrow && !returned_closure(via) { String::from("Closure capture (immutable reborrow)") }
            else if to.is_closure() && !returned_closure(via) { String::from("Closure capture (immutable borrow)") }
            else if *is_reborrow { String::from("Immutable reborrow") }
            else { String::from("Immutable borrow") }
        },
        GivenArrow::MutableBorrow{ is_partial, is_reborrow, to, via, .. } => {
            if *is_partial { String::from("Partial mutable borrow") }
            else if to.is_closure() && *is_reborrow && !returned_closure(via) { String::from("Closure capture (mutable reborrow)") }
            else if to.is_closure() && !returned_closure(via) { String::from("Closure capture (mutable borrow)") }
            // Reborrow: `let r2 = &mut *r;` with r: `&mut T` borrows
            // *through* r — r can't be used while r2 is live and usable
            // again afterwards. Distinct from `&mut r`, which is a
            // fresh borrow of the variable r itself (r2: `&mut &mut T`).
            else if *is_reborrow { String::from("Mutable reborrow") }
            else { String::from("Mutable borrow") }
        },
        // Reached only when the callee isn't a Function RAP — a call
        // through a closure variable (`f(&x)`, `g(r)`); calls to real
        // fns get their reference-passing title from render_arrow's
        // function-target arm instead. Deliberately no "reborrow"
        // wording here: whether `g(r)` reborrows or moves `r` depends
        // on the callee's parameter type, which this event doesn't
        // carry for the closure case, and passing a `&T` is a copy.
        GivenArrow::PassByMutableReference{ .. } => {
            String::from("Pass by mutable reference")
        },
        GivenArrow::PassByStaticReference{ .. } => {
            String::from("Pass by immutable reference")
        },
        _ => panic!("internal state: given arrow has no pass-by-reference title"),
    }
}

/// The title of the arrow from a function to the caller (`f` returns a
/// value): `copy` for a Copy-typed value, `named_call` when the callee is
/// a real function rather than a constructor or macro. An overloaded
/// operator's result (D19) is named by its expression, `a + b`, never by
/// the operator's symbol or method.
pub fn arrow_fn_return_title(copy: bool, named_call: bool, styled_fn: &str, f: &Function) -> String {
    // (txfix19: a result the function builds into what it returns,
    // `Tag { label: s + "!" }`, `Some(String::from("x"))`: the value flow's
    // `returned_paths` says where. The caller receives the enclosing value,
    // never the result itself.)
    if f.mir_result && !f.result_path.is_empty() {
        return format!("{} becomes part of the value returned to the caller", crate::svg_generator::svg_frontend::statement::upper_first_plain(&function_result_in_path(f, &f.result_path)));
    }
    if f.written.as_deref().is_some_and(|w| crate::facts::draw_model::operator_written(w).is_some()) || w_is_method_call(f) {
        let result = function_result(f, "value");
        return if copy { format!("Copy of {result} to the caller") } else { format!("Move from {result} to the caller") };
    }
    match (copy, named_call) {
        // (lfQ, R7: "the value the inline closure returns", never "the
        // inline closure()".)
        (true, _) if f.inline_closure => format!("Copy of {} to the caller", call_returns(f, "the value")),
        (true, true) => format!("Copy of the value {}() returns to the caller", styled_fn),
        (true, false) => format!("Copy from {} to the caller", styled_fn),
        _ => format!("Move from {} to the caller", styled_fn),
    }
}

/// D19: the borrower an operator's call is, in the student's words: the
/// expression as written (`a == b`, `v[i]`, `*r`), never the trait's
/// method (`eq`, `index`, `deref`). With no expression written (a deref
/// coercion), the operation alone.
pub fn operator_borrower(method: &str, expression: Option<&str>) -> String {
    operator_borrower_phrase(method, expression).to_plain()
}

pub(crate) fn operator_borrower_phrase(method: &str, expression: Option<&str>) -> crate::facts::place_wording::PlacePhrase {
    use crate::facts::place_wording::PlacePhrase;
    match (method, expression) {
        ("eq" | "ne" | "lt" | "le" | "gt" | "ge" | "partial_cmp", Some(e)) => PlacePhrase::lead("the comparison ", PlacePhrase::code(e)),
        ("eq" | "ne" | "lt" | "le" | "gt" | "ge" | "partial_cmp", None) => PlacePhrase::plain("a comparison"),
        ("index" | "index_mut", Some(e)) => PlacePhrase::lead("the indexing ", PlacePhrase::code(e)),
        ("index" | "index_mut", None) => PlacePhrase::plain("an index expression"),
        ("deref" | "deref_mut", Some(e)) => PlacePhrase::code(e),
        ("deref" | "deref_mut", None) => PlacePhrase::plain("an implicit dereference"),
        (m, Some(e)) if m.ends_with("_assign") => PlacePhrase::lead("the compound assignment ", PlacePhrase::code(e)),
        (_, Some(e)) => PlacePhrase::lead("the expression ", PlacePhrase::code(e)),
        (_, None) => PlacePhrase::plain("an operator expression"),
    }
}

pub fn field_carried_with(field: &str, into: &str, parent: &str, dest: &str) -> String {
    format!("{} travels with {} when the whole value moves into {}, becoming {}",
        styled_name_html(field), styled_name_html(parent), styled_name_html(dest), styled_name_html(into))
}

pub fn loan_kind_word(loan: &crate::facts::LoanInfo) -> Option<&'static str> {
    use crate::facts::semantics::LoanKind;
    match LoanKind::from(loan.kind) {
        // (rtfix1 F11: a unique borrow of `*r`, a closure's capture through
        // an immutable `&mut` binding, is a mutable reborrow of what r points
        // to; rustc's unique immutable borrow is of the binding r.)
        LoanKind::Unique if loan.lender.starts_with('*') => Some("mutable"),
        LoanKind::Mutable => Some("mutable"), LoanKind::Shared => Some("shared"), LoanKind::Unique => Some("unique immutable"), _ => None,
    }
}

/// A release arrow whose end the drawing model proves (single-source
/// renderer): the holder holds this loan where it ends, so no "If … holds"
/// hedge (G5's hedge is for loans it only may hold). `place` is the
/// borrowed place as the lender's column shows it.
pub(crate) fn proven_loan_end_title(holder: &str, kind: &str, place: &str, value: &str, on_path: bool) -> String {
    let path = if on_path { "On this path, " } else { "" };
    format!("{path}{}'s {kind} borrow of {place} ends. This borrow no longer restricts access to {place}. Ending the borrow doesn't move the {value}",
        styled_name_html(holder))
}

pub(crate) enum ReleaseLink {
    Field(String),
    Call,
    Option,
    Direct,
    Tracked,
}

/// D78: the end of a loan the holder's region contains beside others,
/// one of several lenders it could refer to (`longest(&string1,
/// &string2)`): the borrow checker kept each borrowed until the holder's
/// last use. This is a restriction on the lender, not proof of which
/// reference reached the holder at run time.
pub(crate) fn possible_lender_end_title(holder: &str, kind: &str, lender: &str, value: &str, conditional: bool, still_live: bool, downgraded: bool, link: ReleaseLink) -> String {
    // (`lender` is the place as words, already styled.)
    let holder = styled_name_html(holder);
    let end = if downgraded {
        format!("On paths where {holder}'s shared reference relies on the mutable borrow of {lender}, that borrow ends here")
    } else if conditional && still_live {
        format!("On paths where this {kind} borrow of {lender} is still live, it ends here")
    } else if conditional {
        format!("On paths where this {kind} borrow of {lender} was made, it ends here")
    } else {
        format!("The {kind} borrow of {lender} ends")
    };
    let why = match link {
        ReleaseLink::Field(field) => format!("Using {holder} to access {field} kept {lender} borrowed"),
        ReleaseLink::Call if conditional => format!("The borrow checker includes {lender} among the possible sources of {holder}"),
        ReleaseLink::Call => format!("The borrow checker kept {lender} borrowed while {holder} was in use"),
        ReleaseLink::Option => format!("Rust tracks this loan through the reference that {holder} can hold in Some"),
        ReleaseLink::Direct => format!("The borrow checker kept {lender} borrowed because {holder} could refer to it"),
        ReleaseLink::Tracked => format!("The borrow checker tracked this loan through {holder}"),
    };
    format!("{end}. {why}. This borrow no longer restricts access to {lender}. Ending the borrow doesn't move the {value}")
}

/// An end arrow is anchored on the lender's column. Only an identified
/// loan supplies its kind and borrowed place. A holder can carry different
/// loans on different incoming paths.
pub fn arrow_end_title(from: &ResourceTy, to: &ResourceTy,
    of_ref_var: bool, loan: Option<&crate::facts::LoanInfo>, kind: Option<&str>,
    payload: Option<&(String, &'static str)>, named_end: Option<bool>,
    from_places: &[crate::facts::PlaceId], to_places: &[crate::facts::PlaceId]) -> String {
    let holder = styled_name_html(&from.name());
    if from.is_same_underlying(to) {
        return format!("{holder}'s borrow ends (what it borrows from isn't shown)");
    }
    if let Some((parent, kind)) = payload {
        let parent = styled_name_html(parent);
        return format!("{holder}'s {kind} borrow of the value inside {parent} ends. This borrow no longer restricts access to {parent}");
    }
    let column = styled_name_html(&to.name());
    let box_payload = loan.is_some_and(|l| l.box_payload && to_places.iter().any(|p| l.whole.contains(p)) && l.lender != to.name());
    let place = match loan {
        Some(l) if of_ref_var && l.lender == to.name() => crate::facts::place_wording::reference_slot(&column),
        Some(l) if to.is_ref() && l.through.as_deref() == Some(&to.name()) && l.lender == format!("*{}", to.name()) =>
            crate::facts::place_wording::data_behind(&column),
        Some(_) if box_payload => crate::facts::place_wording::contents_of(&column),
        Some(l) if l.lender == to.name() =>
            styled_name_html(&l.lender),
        _ if of_ref_var => crate::facts::place_wording::reference_slot(&column),
        _ if matches!(to, ResourceTy::Value(r) if r.is_ref()) => crate::facts::place_wording::data_behind(&column),
        _ => column.clone(),
    };
    if let (Some(kind), Some(l)) = (kind, loan) {
        let temporary = l.temp_borrow.filter(|(binding, _)| l.issuance_path.is_empty()
            && from.extract_rap().and_then(|r| r.ref_local()) == Some(*binding)
            && l.lender_local.is_some() && to.extract_rap().and_then(|r| r.owner_local()) == l.lender_local);
        let named = from_places.iter().any(|p| l.direct_holder.as_ref() == Some(p)
                || l.kind == crate::facts::schema::FactBorrowKind::Unique && l.direct_holders.contains(p))
            && (l.lender == to.name() || l.through.as_deref() == Some(&to.name()) && l.lender == format!("*{}", to.name()));
        if l.runs && l.issued_on.is_none() && (temporary.is_some() || named) {
            let plain = temporary.map_or_else(|| of_ref_var || crate::svg_generator::data::holds_copy_value(to), |(_, glue)| !glue);
            let value = if plain { "value" } else { "resource" };
            let access = if box_payload { &column } else { &place };
            return format!("{holder}'s {kind} borrow of {place} ends. This borrow no longer restricts access to {access}. Ending the borrow doesn't move the {value}");
        }
        let same_owner = to.extract_rap().and_then(|r| r.scope_local())
            .is_some_and(|local| l.lender_local == Some(local));
        if l.runs && same_owner && to_places.iter().any(|p| l.whole.contains(p)) && named_end == Some(true)
        {
            let path = if l.issued_on.is_some() || !l.issuance_path.is_empty() {
                "On this path, "
            } else { "" };
            let value = held(of_ref_var || crate::svg_generator::data::holds_copy_value(to));
            let access = if box_payload { &column } else { &place };
            return format!("{path}{holder}'s {kind} borrow of {place} ends. This borrow no longer restricts access to {access}. Ending the borrow doesn't move the {value}");
        }
    }
    let borrow = kind.map_or_else(|| "borrow".to_string(), |kind| format!("{kind} borrow"));
    let downgraded_holder = kind == Some("mutable")
        && !from.extract_rap().is_some_and(|r| r.is_mutref())
        && loan.is_some_and(|l| {
            let mut_store = from_places.iter().any(|p| {
                l.holder_stores.iter().any(|s| {
                    s.place.local == p.local.index() && s.kind == crate::facts::FactBorrowKind::Mut
                })
            });
            !mut_store
                && !from_places
                    .iter()
                    .any(|p| l.direct_holders.iter().any(|h| h.local == p.local))
        });
    let mut title = if downgraded_holder {
        format!("If {holder} keeps a {borrow} affecting {place} live, that borrow ends here. It no longer restricts access to {place}")
    } else {
        format!("If {holder} holds a {borrow} affecting {place}, that borrow ends here. It no longer restricts access to {place}")
    };
    // (lfQ, 1888: a reference slot's possible end states only the slot's
    // restriction. The slot's reference was never moved into the holder,
    // and the movement clause is per-kind boilerplate (teaching contract §2).)
    if named_end == Some(false) && !of_ref_var && loan.is_some_and(|l| l.runs && to_places.iter().any(|p| l.whole.contains(p)))
    {
        let value = held(of_ref_var || crate::svg_generator::data::holds_copy_value(to));
        title.push_str(&format!(". Ending the borrow doesn't move the {value}"));
    }
    title
}

pub fn event_dot_copy_field_returned(field: &str, parent: &str) -> String {
    format!("{} moves as a whole to the caller, carrying {} with it. The field is still Copy",
        styled_name_html(parent), styled_name_html(field))
}

/// The copy transfers the shared reference in the element. The borrow
/// checker may retain extra restrictions from the array's common lifetime.
pub(crate) fn array_reference_copy(
    holder: &str, element: &str, lender: &str, mutable: bool, read_only: bool,
    restrictions: &std::collections::BTreeSet<String>,
) -> String {
    let holder = styled_name_html(holder);
    let element = styled_name_html(element);
    let mut title = format!("{holder} is a reference copied out of {element}. It points to {lender}");
    if mutable {
        title.push_str(&format!(". {holder} gives shared access. The borrow checker keeps the mutable borrow of {lender} live while {holder} is in use"));
    } else {
        title.push_str(&format!(". {holder} immutably borrows a resource and can read it"));
        if read_only {
            title.push_str(&format!(". {lender} is read-only while the borrow is live"));
        }
    }
    if !restrictions.is_empty() {
        let names: Vec<_> = restrictions.iter().cloned().collect();
        title.push_str(&format!(". Through the array's common lifetime, the borrow checker also keeps {} borrowed while {holder} is in use", join_names(&names)));
    }
    title
}

/// The full title of an arrow between two columns: `arrow_title`, then
/// where it comes from and goes to, then the special cases (a returned
/// call result, an `Rc` call, a borrow ending, a `break` alternative, a
/// borrow a call result keeps).
pub fn arrow_full_title(arrow: &crate::svg_generator::data::GivenArrow, from: &ResourceTy, to: &ResourceTy, option_ref: bool) -> String {
    use crate::svg_generator::data::GivenArrow;
    if let GivenArrow::Move { carried_with: Some((parent, dest)), .. } = arrow {
        if !matches!(to, ResourceTy::Caller | ResourceTy::Anonymous) {
            return field_carried_with(&from.name(), &to.name(), parent, dest);
        }
    }
    let mut title = arrow_title(arrow);
    // complete title
    let styled_from_string = styled_name_html(&from.name());
    title = format!("{} from {}", title, styled_from_string);
    let styled_to_string = styled_name_html(&to.name());
    // A by-value capture of a closure literal passed to a call
    // goes into the closure, which is then passed to the callee.
    let into_closure = matches!(arrow,
        GivenArrow::Move { into_closure: true, .. } | GivenArrow::Copy { into_closure: true, .. });
    title = if into_closure {
        format!("{} into the closure passed to {}", title, styled_to_string)
    } else {
        format!("{} to {}", title, styled_to_string)
    };
    // `for w in words`: the arrow into the loop variable moves one
    // element out of the collection, not the collection (#850).
    if let GivenArrow::Move { loop_head: LoopHead::Collection, .. } = arrow {
        title = format!("Move of each element of {} to {}", styled_from_string, styled_to_string);
    }
    // `for y in ys` with Copy elements: each is copied (#1372).
    if let GivenArrow::Move { loop_head: LoopHead::CollectionCopy, .. } = arrow {
        title = format!("Copy of each element of {} to {}", styled_from_string, styled_to_string);
    }
    // `for (s, k) in names`: one arrow per binding, for the part of each
    // element it gets (#1390).
    if let GivenArrow::Move { loop_head: LoopHead::Part { path, copy, .. }, .. } = arrow {
        let what = if *copy { "Copy" } else { "Move" };
        title = format!("{} of {} to {}", what, element_part("each element", path, &styled_from_string), styled_to_string);
    }
    if let (GivenArrow::Move { .. }, ResourceTy::Value(ResourceAccessPoint::Function(f))) = (arrow, from) {
        if f.mir_result && f.callable_result && !to.is_closure() {
            title = arrow_callable_result(f, &styled_to_string);
        } else if !into_closure && title.starts_with("Move from ") && f.written.as_deref().is_some_and(|w| crate::facts::draw_model::operator_written(w).is_some()
            // (D17/D22: a method the source calls on a receiver, `s1.clone`,
            // is named whole, never by the bare method.)
            || w_is_method_call(f) || f.chained_method) {
            // (D19: an overloaded operator's result, by its expression as
            // written, never the operator's symbol or method alone. Only the
            // single renderer sets `written`.)
            title = format!("Move from {} to {}", function_result(f, "value"), styled_to_string);
        }
    }
    // A Copy-typed value a call returns (`let n = v.len();`): the
    // source is the call's result, not a variable (or anything)
    // named like the callee (#737). Constructors (`Some(5)`) and
    // macros keep the plain label.
    if let (GivenArrow::Copy { into_closure: false, .. }, ResourceTy::Value(ResourceAccessPoint::Function(f))) = (arrow, from) {
        let is_call = f.call_kind.map_or(f.mir_result || !f.mir_constructor && !f.name.ends_with('!'),
            |kind| kind == crate::facts::semantics::CallKind::Function);
        if is_call && title.starts_with("Copy from ") {
            // When `to` gets only part of the result (a pattern or
            // `?`), mirror the dot's wording (#733): never claim the
            // call returns the copied value itself.
            let inside = f.inside.as_deref();
            // `let x = Some(one());`: the value goes into a Some value
            // that x holds (#1183).
            let wrapped = match arrow {
                GivenArrow::Copy { into_ctor: Some(c), .. } => Some(ctor_value_phrase(c)),
                _ => None,
            };
            let value = function_result_value(f);
            title = match (inside, wrapped) {
                (None, Some(w)) if f.mir_result => format!("{styled_to_string} receives {w} holding {value}"),
                // (agg2: a result the function returns inside what it builds,
                // `Some(m())`: the caller receives the wrapper.)
                (None, None) if f.mir_result && matches!(to, ResourceTy::Caller) && !f.result_path.is_empty() =>
                    format!("{styled_to_string} receives {}", returned_value_containing(&f.result_path, function_result_in_path(f, &f.result_path))),
                (None, None) if f.mir_result => format!("{styled_to_string} receives {value}"),
                (None, Some(w)) if f.written.is_some() => format!("Copy of {} into {} held by {}", call_returns(f, "the value"), w, styled_to_string),
                (None, None) if f.written.is_some() => format!("Copy of {} to {}", call_returns(f, "the value"), styled_to_string),
                (None, Some(w)) => format!("Copy of the value {}() returns into {} held by {}", styled_from_string, w, styled_to_string),
                (None, None) => format!("Copy of the value {}() returns to {}", styled_from_string, styled_to_string),
                (Some(""), _) => format!("Copy to {}", styled_to_string),
                (Some(w), _) if f.written.is_some() => format!("Copy of {} to {}", call_returns(f, &format!("the value inside the {w}")), styled_to_string),
                (Some(w @ ("Ok" | "Some")), _) => format!("Copy of the value inside the {} that {}() returns to {}", w, styled_from_string, styled_to_string),
                (Some(w), _) => format!("Copy of the value inside the {} {}() returns to {}", w, styled_from_string, styled_to_string),
            };
        }
    }
    // `Rc::clone(&a)` / `a.clone()` / `Rc::downgrade(&a)` make
    // another owner of the same value; the value isn't moved
    // or copied (#373).
    if matches!(arrow, GivenArrow::Move { .. }) {
        if let Some(f) = from.callable_result() {
            let acquired = match to {
                ResourceTy::Value(binding) if !binding.is_fn() && !binding.is_ref() && !binding.is_copy_owner() =>
                    Some(binding.holds_value()),
                _ => None,
            };
            title = callable_result(&styled_to_string, f, acquired);
        } else if let Some(call) = rc_call_of(from) {
            title = arrow_rc_call(&from.name(), &to.name(), call);
        }
    }
    arrow_qualifiers(arrow, title, to, option_ref, false)
}

/// A deferred store changes the destination wording, not the selected
/// break, the extent of a borrow, or its relationship to a call.
pub(crate) fn arrow_qualifiers(arrow: &crate::svg_generator::data::GivenArrow, mut title: String,
    to: &ResourceTy, option_ref: bool, pending: bool) -> String {
    use crate::svg_generator::data::GivenArrow;
    if let GivenArrow::Move { break_alt: Some(alt), .. }
         | GivenArrow::Copy { break_alt: Some(alt), .. }
         | GivenArrow::StaticBorrow { break_alt: Some(alt), .. }
         | GivenArrow::MutableBorrow { break_alt: Some(alt), .. } = arrow {
        if let Some(skipped) = skipped_break_alt(alt) {
            return skipped;
        }
        title.push_str(&break_alt_if_suffix(alt));
    }
    if let GivenArrow::StaticBorrow { via: Some(via), .. }
         | GivenArrow::MutableBorrow { via: Some(via), .. } = arrow {
        title.push_str(&arrow_borrow_via_call_suffix(&to.name(), &via.func, &via.lenders, via.also_unnamed,
            &via.tie, via.carrier, &via.passed_on, option_ref, pending));
    }
    title
}

/// A call written on a receiver (`s1.clone`, `iter.collect`).
fn w_is_method_call(f: &Function) -> bool {
    !f.inline_closure && f.written.as_deref().is_some_and(|w| w.contains('.') && w != f.name)
}

pub fn arrow_callable_result(f: &Function, destination: &str) -> String {
    let call = function_invocation(f);
    match f.inside.as_deref() {
        Some("Ok" | "Some") => {
            let variant = f.inside.as_deref().unwrap();
            format!("If {call} returns {variant}, move its payload to {destination}")
        }
        Some("") if f.inline_closure => format!("Move of a value from the result of {call} to {destination}"),
        Some("") => format!("Move of part of the result of {call} to {destination}"),
        Some(wrapper) => format!("Move of the value inside the {wrapper} {call} returns to {destination}"),
        None => format!("Move of the result of {call} to {destination}"),
    }
}

/// The title of the call icon on the dot of an argument passed by
/// reference (`f(&s)`, `f(&mut s)`): `from_variable` is lent to
/// `function`.
pub(crate) fn arrow_call_title_clauses(arrow: &crate::svg_generator::data::GivenArrow, function: &Function, from_variable: &ResourceTy, shared_argument: bool) -> Vec<crate::svg_generator::svg_frontend::statement::Clause> {
    use crate::svg_generator::data::GivenArrow;
    use crate::svg_generator::svg_frontend::statement::Clause;
    let styled_from_name = styled_name_html(&from_variable.name());
    if function.call_receiver == Some(true) {
        let call = mutable_receiver_call(function);
        return vec![Clause::new(format!("{styled_from_name} is passed to {call} by mutable reference. The call may read or write it"))];
    }
    let styled_fn_name = match &function.operator_phrase {
        Some(phrase) => phrase.split('`').enumerate().map(|(i, part)| if i % 2 == 1 { styled_name_html(part) } else { part.to_owned() }).collect(),
        // (D19: an operator named as one, "passed to the + operator", never
        // as a call to its symbol.)
        None if function.operator => format!("the {} operator", styled_name_html(&function.name)),
        None => styled_name_html(&function.name),
    };
    // (A sentence that starts with the operator's words: "The comparison ...".)
    let fn_subject = match styled_fn_name.strip_prefix("the ") {
        Some(rest) => format!("The {rest}"),
        None => styled_fn_name.clone(),
    };
    // `k[0].push('!')` with k an array of `&mut String` (#1319): push
    // writes through the reference in k[0], not through k's value.
    let styled_via = match arrow {
        GivenArrow::PassByMutableReference { deep: Some(d @ DeepPlace { elem: Some(_), .. }), .. }
        | GivenArrow::PassByStaticReference { deep: Some(d @ DeepPlace { elem: Some(_), .. }), .. } =>
            styled_name_html(&d.via(&from_variable.name())),
        _ => styled_from_name.clone(),
    };

        let (implicit, of_ref_var, mutable, reborrow, part) = match arrow {
            GivenArrow::PassByStaticReference { implicit, of_ref_var, part, .. } => (implicit, *of_ref_var, false, false, part.as_deref()),
            GivenArrow::PassByMutableReference { implicit, of_ref_var, is_reborrow, part, .. } => (implicit, *of_ref_var, !shared_argument, *is_reborrow, part.as_deref()),
            _ => unreachable!("expected a pass-by-reference arrow"),
        };
        let reborrow_suffix: String = match arrow {
            // (D19: an operator's expression doesn't return; it is evaluated.)
            GivenArrow::PassByMutableReference { is_reborrow: true, ends_at_call: true, repointed_reborrow: true, .. } if !(function.operator || function.operator_phrase.is_some()) => format!(
                " (mutable reborrow — the reference {} held can't be used until {} returns, but {} itself can be given a new reference)",
                styled_from_name, styled_fn_name, styled_from_name,
            ),
            GivenArrow::PassByMutableReference { is_reborrow: true, ends_at_call: true, .. } if function.operator || function.operator_phrase.is_some() => format!(
                " (mutable reborrow — {} can't be used until {} has been evaluated)",
                styled_from_name, styled_fn_name,
            ),
            // (r57k3 B4: only reserved while the arguments run,
            // `a.push_str(&b.len().to_string())`: a can still be read there.)
            GivenArrow::PassByMutableReference { is_reborrow: true, ends_at_call: true, reserved: true, .. } => format!(
                " (mutable reborrow — until {1} is called, {0} can still be read; after that, {0} can't be used until {1} returns)",
                styled_from_name, styled_fn_name,
            ),
            GivenArrow::PassByMutableReference { is_reborrow: true, ends_at_call: true, .. } => format!(
                " (mutable reborrow — {} can't be used until {} returns)",
                styled_from_name, styled_fn_name,
            ),
            GivenArrow::PassByMutableReference { is_reborrow: true, ends_at_call: false, repointed_reborrow: true, .. } => format!(
                " (mutable reborrow — the reference {} holds can't be used while the borrow is live, but {} itself can be given a new reference)",
                styled_from_name, styled_from_name,
            ),
            GivenArrow::PassByMutableReference { is_reborrow: true, ends_at_call: false, .. } => format!(
                " (mutable reborrow — {} can't be used while the reborrow is live)",
                styled_from_name,
            ),
            _ => String::new(),
        };
        // `&self` method on a value with interior mutability
        // (`c.set(2)` on a Cell, `cell.borrow_mut()`,
        // `m.lock()`, atomics): the borrow checker sees a
        // shared borrow, but the value inside can change,
        // so "reads from" would be false (#203). Not for a callee
        // that only reads it (`Rc::clone`, `Cell::get`; bkfix3).
        let interior = match arrow { GivenArrow::PassByStaticReference { interior, .. } => *interior, _ => InteriorAccess::MayChange };
        let interior_mut = matches!(arrow, GivenArrow::PassByStaticReference { implicit: ImplicitRef::No | ImplicitRef::Autoref | ImplicitRef::Receiver { .. }, .. })
            && interior != InteriorAccess::ReadOnly
            && from_variable.extract_rap().map_or(false, |r| r.has_interior_mut());
        // The same through a shared reference to such a value (`r.set(2)`
        // with `r: &Cell<i32>`, #1149).
        let interior_mut_through_ref = matches!(arrow, GivenArrow::PassByStaticReference { pointee_interior_mut: true, .. });
        // The callee's signature lets it store the reference
        // (`point(&mut hold, &t)`, #513): the borrow lasts past
        // the call, until the borrow checker ends it.
        let stored_suffix: String = match arrow {
            GivenArrow::PassByStaticReference { stored_in: StoredIn(Some(place), moved_to, copied_to, alternatives, cloned_to, moves_of_clone, made_to), .. }
            | GivenArrow::PassByMutableReference { stored_in: StoredIn(Some(place), moved_to, copied_to, alternatives, cloned_to, moves_of_clone, made_to), .. } => {
                let styled_place = styled_name_html(&place.slot);
                let holder = styled_name_html(&place.holder);
                // The place's value moves on while the borrow is live
                // (`let w = hold;`, `let w = pass(hold);`): the borrow
                // goes with it (#990).
                let moved_on = match moved_to.as_slice() {
                    [] => String::new(),
                    [one] => format!(
                        ", and after the borrow moves on to {0}, while {0} is in use",
                        styled_name_html(one),
                    ),
                    // Moves in different arms: only one happens (#997).
                    many if *alternatives => {
                        let names: Vec<String> = many.iter().map(|n| styled_name_html(n)).collect();
                        let (last, rest) = names.split_last().expect("two or more");
                        format!(
                            ", and after the borrow moves on to {}{} or {} (whichever branch runs), while that variable is in use",
                            rest.join(", "), if rest.len() > 1 { "," } else { "" }, last,
                        )
                    }
                    many => format!(
                        ", and after the borrow moves on to {}, while each of them is in use",
                        many.iter().map(|n| styled_name_html(n)).collect::<Vec<_>>().join(", then "),
                    ),
                };
                // A copy of the place's value (`let w = hold;` with
                // `hold: Option<&String>`) holds the borrow too (#997),
                // and so does a clone (`let w = hold.clone();`, #1003):
                // its references are copies of hold's. (It is called a
                // clone, not a copy: hold's type needn't be Copy.) So
                // does another value made from hold's whose type rustc
                // ties to the borrow (`let w: Vec<&String> =
                // hold.iter().copied().collect();`, #1015).
                let also = |names: &[String], one: &str, many: &str| match names {
                    [] => String::new(),
                    [n] => format!(", and while {}, {} {}, is in use", styled_name_html(n), one, styled_place),
                    names => format!(
                        ", and while {}, {} {}, are in use",
                        join_names(&names.iter().map(|n| styled_name_html(n)).collect::<Vec<_>>()),
                        many, styled_place,
                    ),
                };
                let copied = also(copied_to, "a copy of", "copies of");
                let cloned = also(cloned_to, "a clone of", "clones of");
                // Each value made from another is named with its source
                // (`x`, made from w, after `let w = hold.clone();`).
                let mut made = String::new();
                let mut rest: &[(String, String)] = made_to;
                while let Some((_, src)) = rest.first() {
                    let n = rest.iter().take_while(|(_, s)| s == src).count();
                    let names: Vec<String> = rest[..n].iter().map(|(d, _)| styled_name_html(d)).collect();
                    made.push_str(&format!(
                        ", and while {}, made from {}, {} in use",
                        join_names(&names), styled_name_html(src), if n == 1 { "is" } else { "are" },
                    ));
                    rest = &rest[n..];
                }
                // A move of a clone's value comes after the clone.
                let later = if *moves_of_clone { [copied, cloned, made, moved_on] } else { [moved_on, copied, cloned, made] };
                let sibling_use = if place.sibling_use {
                    format!(". Use of another field of {holder} can keep this borrow live.")
                } else {
                    String::new()
                };
                format!(
                    "; {}'s signature lets it store this reference in {}, so {} stays borrowed while {} is in use{}{}",
                    styled_fn_name, styled_place, styled_from_name, holder, later.concat(), sibling_use,
                )
            }
            _ => String::new(),
        };
        // The argument is one of several `break` values of a
        // `loop` (`take(loop { if c { break ra; } else {
        // break rb; } })`, #662): passed only if that `break`
        // ended the loop. Said right after the argument, as
        // the reborrow note holds whichever `break` ran.
        let alt = match arrow {
            GivenArrow::PassByStaticReference { break_alt: Some(alt), .. }
            | GivenArrow::PassByMutableReference { break_alt: Some(alt), .. } => Some(alt),
            _ => None,
        };
        let alt_suffix = alt.map_or(String::new(), break_alt_if_suffix);
        if interior_mut_through_ref {
            if alt.is_none() && stored_suffix.is_empty() {
                fn_dot_shared_ref_interior_mut_clauses(&function.name, &from_variable.name(), interior)
            } else {
                let msg = fn_dot_shared_ref_interior_mut(&function.name, &from_variable.name(), interior);
                vec![Clause::new(alt.map_or(msg.clone(), |a| with_break_alt_lend(&msg, a)) + &stored_suffix)]
            }
        } else if interior_mut {
            let msg = fn_dot_shared_borrow_interior_mut(&function.name, &from_variable.name(), interior);
            vec![Clause::new(alt.map_or(msg.clone(), |a| with_break_alt_lend(&msg, a)) + &stored_suffix)]
        } else {
            let kind = if mutable { "mutable" } else { "shared" };
            let receiver = match implicit {
                ImplicitRef::Receiver { autoref: true, .. } => " (as self, implicitly borrowed)",
                ImplicitRef::Receiver { autoref: false, .. } => " (as self)",
                ImplicitRef::Autoref | ImplicitRef::Comparison { .. } => " (implicitly borrowed)",
                _ => "",
            };
            let access = if mutable { "read or write" } else { "read" };
            let tail_suffix = format!("{reborrow_suffix}{stored_suffix}");
            let two = |s1: String, s2: String| {
                if tail_suffix.is_empty() {
                    vec![Clause::new(format!("{s1}.")), Clause::new(s2)]
                } else {
                    vec![Clause::new(format!("{s1}. {s2}{tail_suffix}"))]
                }
            };
            if let ImplicitRef::ArgumentParts(parts) = implicit {
                let text = parts
                    .iter()
                    .map(|(source, part, part_mut)| {
                        let part_kind = if *part_mut { "mutable" } else { "shared" };
                        format!("A {part_kind} reference to {source} goes into {part}")
                    })
                    .collect::<Vec<_>>()
                    .join(". ");
                let has_mut = parts.iter().any(|(_, _, m)| *m);
                let has_shared = parts.iter().any(|(_, _, m)| !*m);
                let access_clause = match (has_mut, has_shared) {
                    (true, true) => format!("{fn_subject} may read or write through the mutable reference and read through the shared reference"),
                    (true, false) => format!("{fn_subject} may read or write through the reference"),
                    (false, _) => format!("{fn_subject} may read through the reference"),
                };
                two(format!("{text}{alt_suffix}"), access_clause)
            } else if matches!(arrow, GivenArrow::PassByMutableReference { manually_takes: true, .. }) {
                vec![Clause::new(format!("{fn_subject} takes an exclusive borrow of the ManuallyDrop wrapper and reads out the inner value, leaving the wrapper's storage unchanged{alt_suffix}{tail_suffix}"))]
            } else if let ImplicitRef::Capture { place, unique, interior_mut } = implicit {
                // (rtfix1 F11: a unique capture of `*r` is the closure's
                // mutable reborrow through `r`, MIR `&mut (*r)`: the closure
                // writes through it. The unique immutable borrow is of `r`,
                // the binding, which the capture's arrow states.)
                let how = if *unique && !place.starts_with('*') { "unique immutable reference" } else if mutable || *unique { "mutable reference" } else { "reference" };
                let access = if *interior_mut && !mutable && !unique { ". Its contents can change even through a shared borrow" } else { "" };
                vec![Clause::new(format!("{fn_subject} captures {} by {how}{alt_suffix}{access}{tail_suffix}", styled_name_html(place)))]
            } else if let ImplicitRef::MacroArg { place, written, copy } | ImplicitRef::FormatArg { place, written, copy } = implicit {
                let purpose = if matches!(implicit, ImplicitRef::FormatArg { .. }) { " for formatting" } else { "" };
                let operand = place.as_deref().map(styled_name_html).unwrap_or_else(|| "its argument".into());
                // (clfix1, maintainer 12-10; txfix16: a Copy operand, a shared
                // reference or an `i32` such as `*y` behind `&mut i32`, could
                // never be moved: no "isn't moved" for it.)
                let kept = if *copy { String::new() }
                    else if place.is_some() { format!(", so {operand} isn't moved") }
                    else { ", so the borrow doesn't move the argument".into() };
                match (written, place) {
                    // (txfix2: the operand is a borrow the student wrote, `&s`:
                    // the macro is handed that reference; nothing implicit.)
                    (Some((w, m)), Some(_)) => {
                        let how = if *m { "mutable" } else { "shared" };
                        vec![Clause::new(format!("The {how} reference {} is passed to {styled_fn_name}{purpose}{alt_suffix}{kept}{tail_suffix}", styled_name_html(w)))]
                    }
                    _ => vec![Clause::new(format!("{fn_subject} borrows {operand}{purpose} through an implicit {kind} reference{alt_suffix}{kept}{tail_suffix}"))],
                }
            } else if let ImplicitRef::Comparison { place } | ImplicitRef::Receiver { place, .. } = implicit {
                if matches!(implicit, ImplicitRef::Receiver { .. }) && from_variable.is_ref()
                    && !of_ref_var && place.as_deref() == Some(&format!("*{}", from_variable.name())) {
                    two(format!("A {kind} reference through {styled_via} is passed to {styled_fn_name}{receiver}{alt_suffix}"), format!("{fn_subject} may {access} through it"))
                } else if let Some(part) = part.filter(|_| place.as_deref().is_some_and(|p| p == from_variable.name().as_str())) {
                    // (sp1 A3: the receiver is a part of the column, by MIR.)
                    two(format!("A {kind} reference to {part} is passed to {styled_fn_name}{receiver}{alt_suffix}"), format!("{fn_subject} may {access} it"))
                } else if let Some(p) = place {
                    let operand = styled_name_html(p);
                    two(format!("{operand} is passed to {styled_fn_name} by {kind} reference{receiver}{alt_suffix}"), format!("{fn_subject} may {access} it"))
                } else {
                    two(format!("{fn_subject} takes a {kind} reference{receiver}{alt_suffix}"), format!("It may {access} through that reference"))
                }
            } else if reborrow || (!of_ref_var && matches!(from_variable, ResourceTy::Value(r) if r.is_ref())) {
                if let Some(part) = part.filter(|_| styled_via == styled_from_name) {
                    two(format!("A {kind} reference to {part} (through {styled_via}) is passed to {styled_fn_name}{receiver}{alt_suffix}"), format!("{fn_subject} may {access} through it"))
                } else {
                    two(format!("A {kind} reference through {styled_via} is passed to {styled_fn_name}{receiver}{alt_suffix}"), format!("{fn_subject} may {access} through it"))
                }
            } else if let Some(part) = part.filter(|_| styled_via == styled_from_name) {
                // (sp1 A3: the operand is a part of the column, by MIR,
                // `&mut slots[0]`: never "slots is passed".)
                two(format!("A {kind} reference to {part} is passed to {styled_fn_name}{receiver}{alt_suffix}"), format!("{fn_subject} may {access} it"))
            } else {
                two(format!("{styled_via} is passed to {styled_fn_name} by {kind} reference{receiver}{alt_suffix}"), format!("{fn_subject} may {access} it"))
            }
        }
}

pub(crate) fn mem_transfer(effect: crate::facts::call_wording::ReferenceArgument, destination: Option<&str>) -> &'static str {
    use crate::facts::call_wording::ReferenceArgument::*;
    match (effect, destination.is_some()) {
        (Replace, true) => "The call stores the replacement in the borrowed place and returns the old value to ",
        (Replace, false) => "The call stores the replacement in the borrowed place and returns the old value.",
        (Take, true) => "The call stores the type's default value in the borrowed place and returns the old value to ",
        (Take, false) => "The call stores the type's default value in the borrowed place and returns the old value.",
        (Swap, _) => "The values in the two borrowed places exchange places.",
    }
}

/* Approximation notes (`ApproxNote`): what a figure simplifies, added to
   the tooltip of a dot drawn on the construct anyway. Each is one
   sentence in parentheses that says what RustViz doesn't draw, never
   that what it draws is complete. */

// On a loop's first dot drawn for a pass (#853), one per loop. The
// figure shows the body once; the loop may run it any number of times
// (also none, or once before a `break`), so this says no more than that.
// `declares`: the loop declares variables (its pattern, a `let` in its
// body, a `while let` binding), which every pass that gets there
// makes anew. `at_most_once`: every pass leaves the loop (#1467), so it
// never runs more than once, but a `while` / `for` may not run at all.
pub fn approx_note_loop(declares: bool, at_most_once: bool) -> String {
    if at_most_once {
        let fresh = if declares { " Each pass gets fresh local variables." } else { "" };
        format!("(RustViz shows one pass. The body runs at most once.{fresh})")
    } else if declares {
        "(RustViz shows one pass. Each pass gets fresh local variables.)".to_owned()
    } else {
        "(RustViz draws one pass through this loop.)".to_owned()
    }
}

// A `loop` (or an irrefutable `while let`) no back edge of which runs:
// no pass comes back to its start, so the pass drawn is all of it.
// (r57k4 E3a: not "every path through its body leaves the loop": a path
// can also stay in it for ever, an endless inner `loop`.)
pub fn approx_note_loop_once() -> String {
    "(RustViz draws one pass through this loop, and it never runs a second: no path through its body comes back to its start.)".to_owned()
}

// On the receiver's dot of `c.borrow()` / `c.borrow_mut()` (c a RefCell;
// #685). The compile-time shared borrow is what's drawn; RefCell's own
// run-time borrow lasts until the Ref / RefMut is dropped (whose drop
// may itself be drawn, as a temporary's).
pub fn approx_note_refcell(method: &str) -> String {
    let guard = if method == "borrow_mut" { "RefMut" } else { "Ref" };
    format!(
        "(RefCell also tracks this borrow at run time, until the {} that {} returns is dropped; RustViz doesn't draw run-time borrows.)",
        guard, styled_name_html(method)
    )
}

// On the receiver's dot of `m.lock()` (Mutex), `l.read()` / `l.write()`
// (RwLock; #685). `reading`: Some for an RwLock.
pub fn approx_note_lock(kind: &str, method: &str, reading: Option<bool>) -> String {
    let how = match reading {
        Some(true) => " for reading",
        Some(false) => " for writing",
        None => "",
    };
    format!(
        "(The {} stays locked{} until the guard that {} returns is dropped; RustViz doesn't draw the lock.)",
        kind, how, styled_name_html(method)
    )
}

// On p's dot where `*p` reads or writes through the raw pointer p
// (#194): it's drawn on p's column only.
pub fn approx_note_raw_deref(name: &str) -> String {
    format!(
        "({0} is a raw pointer; RustViz doesn't show this on what {0} points to.)",
        styled_name_html(name)
    )
}

// On the first binding's dot at the end of the block of `let r = if c {
// &String::from("x") } else { &s };` (#1383): the temporary a branch
// borrows, which Rust extends to the end of the block, has no column.
pub fn approx_note_branch_extended_temp(name: &str, code: Option<&str>, line: usize) -> String {
    let what = match code {
        Some(c) => format!("{} on line {}", styled_name_html(c), line),
        None => format!("the borrow of a temporary on line {}", line),
    };
    format!(
        "(If {} ran, the temporary it borrows is dropped here: The original binding of {} extended the temporary’s lifetime to the end of this block. RustViz doesn't draw a column for this temporary.)",
        what,
        styled_name_html(name)
    )
}

// On p's first dot for `let p = &mut x as *mut T;` (#194): x's column
// draws no borrow for p. (txfix18 C083: it does draw the reference borrow
// `&mut x` that the cast converts, a loan the cast alone uses, so the
// note doesn't say x's column "shows nothing here".)
pub fn approx_note_raw_cast(name: &str, lender: &str) -> String {
    format!(
        "({0} is a raw pointer to {1}; RustViz doesn't draw raw pointers as borrows: the reference to {1} that the cast converts is used only by the cast, and nothing on {1}'s column stands for {0}.)",
        styled_name_html(name), styled_name_html(lender)
    )
}

// On the collection's dot for `*slots[0]` with slots[0] a reference
// (#689): which variable it borrows from isn't known statically.
pub fn approx_note_element_ref(place: &str) -> String {
    format!(
        "(RustViz doesn't follow {} to what it points to, so this isn't drawn on the variable it borrows from.)",
        styled_name_html(place)
    )
}

// On the first dot of a closure with captures (#133, #278, #347).
pub fn approx_note_closure(name: &str) -> String {
    format!(
        "(RustViz draws {0}'s captures here; the uses in {0}'s body aren't drawn where {0} is called.)",
        styled_name_html(name)
    )
}

// clos1: the same, for a closure whose body is drawn inline, in a frame
// over the rows it is written on (`closure_inline`).
pub fn approx_note_closure_inline(name: &str) -> String {
    format!(
        "(RustViz draws {0}'s captures here and {0}'s body in the frame where it is written; that code runs each time {0} is called.)",
        styled_name_html(name)
    )
}

// On the first dot of a variable holding an async block (#135).
pub fn approx_note_async_block(name: &str) -> String {
    format!(
        "(RustViz doesn't draw the async block's body, which runs when {} is polled.)",
        styled_name_html(name)
    )
}

// On the first dot of a variable holding the future an async fn call
// returns (#135).
pub fn approx_note_async_call(name: &str, fn_name: &str) -> String {
    format!(
        "({1} is an async fn; RustViz doesn't draw its body, which runs when {0} is polled.)",
        styled_name_html(name), styled_name_html(fn_name)
    )
}

// On the first dot of each parameter of an async fn (#135).
pub fn approx_note_async_fn(fn_name: &str) -> String {
    format!(
        "({} is an async fn; RustViz doesn't draw its body, which runs when the future it returns is polled.)",
        styled_name_html(fn_name)
    )
}

/// Whether `name` is a temporary's column label (`temporary_label`).
pub fn is_temporary_name(name: &str) -> bool {
    name == "(temporary)" || (name.starts_with("(temporary ") && name.ends_with(')'))
}

/// Present an exact call-result place. Names and offsets come from typed MIR
/// projections, never from the destination's name or an `inside` string.
pub(crate) fn projected_call_result(
    origin: &crate::facts::draw_model::CallResultOrigin, callee: &str, destination: &str, copied: bool,
) -> String {
    use crate::facts::draw_model::ResultProjection;
    let mut value = crate::facts::draw_model::result_words(callee, &|n: &str| styled_name_html(n));
    for step in &origin.projection {
        value = match step {
            ResultProjection::Deref => format!("the value pointed to by {value}"),
            ResultProjection::Payload { variant, field } => {
                let payload = format!("the {} payload of {value}", styled_name_html(variant));
                match field { Some(field) => format!("field {} of {payload}", styled_name_html(field)), None => payload }
            }
            ResultProjection::Field(name) => format!("field {} of {value}", styled_name_html(name)),
            ResultProjection::Element { offset: Some(offset), from_end: false } => format!("element {offset} of {value}"),
            ResultProjection::Element { offset: Some(offset), from_end: true } => crate::facts::place_wording::from_end_element(*offset, &value),
            ResultProjection::Element { offset: None, .. } => format!("an element of {value}"),
            ResultProjection::Subslice { from, to, from_end } => {
                let end = if *from_end { if *to == 0 { String::new() } else { format!("len - {to}") } } else { to.to_string() };
                format!("the subslice [{from}..{end}] of {value}")
            }
        };
    }
    let destination = styled_name_html(destination);
    match origin.borrow {
        Some("mut") => format!("{destination} receives a mutable reference to {value}; the data is not copied"),
        Some(_) => format!("{destination} receives a shared reference to {value}; the data is not copied"),
        None if copied => format!("Copy of {value} to {destination}"),
        None => format!("Move of {value} to {destination}"),
    }
}

#[cfg(test)]
mod implicit_else_path_tests {
    use super::{on_arm_path, the_arm_path};
    use crate::svg_generator::data::{NO_ELSE_ARM, NO_ELSE_LET_ARM};

    fn n(s: &str) -> String { s.to_owned() }

    #[test]
    fn implicit_else_names_each_condition() {
        let path = "condition false: stop() is false / condition false: done() is false";
        assert_eq!(on_arm_path(path, n), "If stop() is false and done() is false");
        assert_eq!(the_arm_path(path, n), "the path where stop() is false and done() is false");
        assert_eq!(on_arm_path("If / condition false: stop() is false", n), "On the If path, if stop() is false");
        assert_eq!(on_arm_path("condition false: `n / 2 == 0` is false / condition false: `stop()` is false", n),
            "If n / 2 == 0 is false and stop() is false");
    }

    // D71.3 (crfix3): an implicit-else label anywhere in a path is said
    // as its clause, never by its internal token ("condition false").
    #[test]
    fn implicit_else_labels_are_said_as_clauses_wherever_they_sit() {
        let path = |ls: &[&str]| ls.join(" / ");
        assert_eq!(on_arm_path(NO_ELSE_ARM, n), "If the condition is false");
        assert_eq!(on_arm_path(NO_ELSE_LET_ARM, n), "If the pattern doesn't match");
        assert_eq!(on_arm_path(&path(&["If", NO_ELSE_ARM]), n), "On the If path, if the condition is false");
        assert_eq!(on_arm_path(&path(&[NO_ELSE_ARM, "If"]), n), "If the condition is false, on the If path");
        assert_eq!(on_arm_path(&path(&[NO_ELSE_ARM, NO_ELSE_ARM]), n), "If both conditions are false");
        assert_eq!(on_arm_path(&path(&["Else", "If"]), n), "On the Else / If path");
        assert_eq!(the_arm_path(&path(&["If let", NO_ELSE_ARM]), n), "the If let path where the condition is false");
        assert_eq!(the_arm_path(&path(&[NO_ELSE_ARM, "If let"]), n), "the path where the condition is false, then the If let path");
        assert_eq!(the_arm_path(&path(&[NO_ELSE_LET_ARM, NO_ELSE_LET_ARM]), n), "the path where neither pattern matches");
        for s in [on_arm_path(&path(&[NO_ELSE_ARM, NO_ELSE_ARM, "If"]), n), the_arm_path(&path(&["Else", NO_ELSE_LET_ARM, "0"]), n)] {
            assert!(!s.contains(NO_ELSE_ARM) && !s.contains(NO_ELSE_LET_ARM), "{s}");
        }
    }

    // fubatch2 item 4: `if false { … }`'s other path is said by what
    // happens on it, never "If false is false".
    #[test]
    fn literal_condition_path_says_the_body_is_skipped() {
        let label = format!("condition false: {}", crate::svg_generator::data::SKIPPED_BODY_CASE);
        assert_eq!(on_arm_path(&label, n), "On the path where the if body is skipped (its condition is false)");
        assert_eq!(the_arm_path(&label, n), "the path where the if body is skipped (its condition is false)");
        assert_eq!(on_arm_path(&format!("If / {label}"), n), "On the If path, on the path where the if body is skipped (its condition is false)");
    }
}

#[cfg(test)]
mod escape_tests {
    use super::escape_tooltip_name;

    // bkfix3 (m_01): a run of spaces in a string literal survives HTML's
    // whitespace collapsing; spaces in code outside literals don't change.
    #[test]
    fn literal_space_runs_are_non_breaking() {
        let nb = "&amp;nbsp;";
        let q = "&amp;quot;";
        assert_eq!(escape_tooltip_name("\"   \""), format!("{q}{nb}{nb}{nb}{q}"));
        assert_eq!(escape_tooltip_name("\"a b\""), format!("{q}a b{q}"));
        assert_eq!(escape_tooltip_name("f(a,  b)"), "f(a,  b)");
        assert_eq!(escape_tooltip_name("\"x\\\"  y\""), format!("{q}x\\{q}{nb}{nb}y{q}"));
        assert_eq!(escape_tooltip_name("'\"'  == c"), format!("'{q}'  == c"));
        assert_eq!(escape_tooltip_name("a < b && c"), "a &amp;lt; b &amp;amp;&amp;amp; c");
    }
}
