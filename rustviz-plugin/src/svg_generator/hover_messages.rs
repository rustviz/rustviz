use crate::svg_generator::data::{BranchExit, EarlyReturns, LoopExits, LoopLeft, NeverReturns, NoDropExit, ResourceAccessPoint, TempPart, IF_LET_ARM};


/* Event Dot messages: shows up when someone hovers over a dot */

use crate::svg_generator::data::{AltRuntime, ArgTie, BorrowVia, ChainFailHow, ChainRef, ChainUse, FailPath, NoValueBefore, RcCall, RcDrop, StaticLender, TryMove, TupleDropAt, TupleLeft, TiedInputs, ViaCarrier};
/// Escape a name (`s`, `p.x`, or an operator such as `<` or `&`) for a
/// tooltip. A tooltip is HTML stored in an SVG attribute that is written
/// without escaping (the span markup around names is already in its
/// escaped form, `&lt;span …&gt;`), so a name needs two levels: `<`
/// becomes `&lt;` in the HTML, which is `&amp;lt;` in the attribute. A
/// bare `<` or `&` made the SVG invalid XML (#376).
pub fn escape_tooltip_name(name: &str) -> String {
    name.replace('&', "&amp;amp;")
        .replace('<', "&amp;lt;")
        .replace('>', "&amp;gt;")
        .replace('"', "&amp;quot;")
}

/// Make every `data-tooltip-text="..."` value in a finished SVG valid XML
/// (#1049). Names go through `escape_tooltip_name`, but the prose around
/// them is written in many places and may quote Rust operators (`&&`,
/// `<`), so a bare `&` or `<` in an attribute value is escaped here, once,
/// for all of them. An `&` that already starts an entity (`&lt;`, `&amp;`,
/// `&#38;`) is left alone, so the span markup and escaped names are
/// unchanged.
pub fn escape_tooltip_attrs(svg: &str) -> String {
    const KEY: &str = "data-tooltip-text=\"";
    let mut out = String::with_capacity(svg.len() + 16);
    let mut rest = svg;
    while let Some(i) = rest.find(KEY) {
        let (head, tail) = rest.split_at(i + KEY.len());
        out.push_str(head);
        let end = tail.find('"').unwrap_or(tail.len());
        let (value, after) = tail.split_at(end);
        let bytes = value.as_bytes();
        for (j, c) in value.char_indices() {
            match c {
                '<' => out.push_str("&lt;"),
                '&' if !starts_entity(&bytes[j + 1..]) => out.push_str("&amp;"),
                _ => out.push(c),
            }
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The tooltips of a finished SVG, ready to write: `escape_tooltip_attrs`,
/// and (RV3_SINGLE, fx5) each note that starts with plain words capitalized.
pub fn finish_tooltips(svg: &str) -> String {
    if !crate::svg_generator::svg_frontend::timeline_panel::single::enabled() { return escape_tooltip_attrs(svg); }
    const KEY: &str = "data-tooltip-text=\"";
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(i) = rest.find(KEY) {
        let (head, tail) = rest.split_at(i + KEY.len());
        out.push_str(head);
        let end = tail.find('"').unwrap_or(tail.len());
        out.push_str(&capitalize_note_starts(&tail[..end]));
        rest = &tail[end..];
    }
    out.push_str(rest);
    escape_tooltip_attrs(&out)
}

/// fx5: the first letter of the tooltip and of each of its `<br>` lines
/// (after a bullet) upper-cased when plain text starts it ("a shared
/// reference to x is passed to f" is a sentence). A line that starts with a
/// code name (a `&lt;span` first) is left alone.
fn capitalize_note_starts(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut line_start = true;
    let mut rest = value;
    while !rest.is_empty() {
        if line_start {
            let (bullet, after) = match rest.strip_prefix("\u{2022} ") { Some(a) => ("\u{2022} ", a), None => ("", rest) };
            out.push_str(bullet);
            let mut chars = after.chars();
            match chars.next() {
                Some(c) if c.is_ascii_lowercase() => { out.push(c.to_ascii_uppercase()); rest = chars.as_str(); }
                _ => rest = after,
            }
            line_start = false;
            continue;
        }
        for br in ["<br>", "&lt;br&gt;"] {
            if let Some(a) = rest.strip_prefix(br) { out.push_str(br); rest = a; line_start = true; }
        }
        if line_start { continue; }
        let c = rest.chars().next().unwrap();
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// True if `b` (the bytes after an `&`) is `name;`, `#digits;` or
/// `#xhex;`.
fn starts_entity(b: &[u8]) -> bool {
    let (skip, n) = match (b.first(), b.get(1)) {
        (Some(b'#'), Some(b'x')) => (2, b[2..].iter().take_while(|c| c.is_ascii_hexdigit()).count()),
        (Some(b'#'), _) => (1, b[1..].iter().take_while(|c| c.is_ascii_digit()).count()),
        _ => (0, b.iter().take_while(|c| c.is_ascii_alphanumeric()).count()),
    };
    n > 0 && b.get(skip + n) == Some(&b';')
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

// 1   0 （0 is initialized by let 0 = &1)
//     |
//     *   the star event
// 
// example: 
// fn calculate_length(s: &String) -> usize { // s is a reference to a String
//     s.len()      // a REF_GO_OUT_OF_SCOPE event
// } // Here, s goes out of scope. But because it does not have ownership of what
//   // it refers to, nothing happens.
pub fn event_dot_ref_go_out_of_scope(my_name: &String) -> String {
    // update styling
    let my_name_fmt = styled_name_html(my_name);
    
    format!(
        "{0} goes out of scope",
        my_name_fmt
    )
}

// 0
// |
// *   the star event
//
pub fn event_dot_owner_go_out_of_scope(my_name: &String) -> String {
    // update styling
    let my_name_fmt = styled_name_html(my_name);

    format!(
        "{0} goes out of scope", //we shouldn't say "the resource is dropped"
        my_name_fmt              //because we don't distinguish if the resource
    )                             //was moved from the variable earlier.
}

// Closure binding goes out of scope. The closure value is dropped,
// which in turn drops each move-captured upvar — `move_capture_count`
// is how many of those there are. Reaches the timeline only when
// the count is at least one (borrow-only and capture-less closures
// take the plain owner-OOS path), so the singular/plural branch
// only needs to handle ≥1.
pub fn event_dot_closure_go_out_of_scope(my_name: &String, move_capture_count: usize) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let (noun, verb) = if move_capture_count == 1 {
        ("resource", "is")
    } else {
        ("resources", "are")
    };
    format!(
        "{0} goes out of scope. Its {1} captured {2} {3} dropped.",
        my_name_fmt, move_capture_count, noun, verb
    )
}

// A `Box` whose whole contents were moved out (`take(*b)`, #609) goes
// out of scope without dropping the value that was moved. Its heap
// allocation is freed; a zero-sized payload has none (#1608).
pub fn event_dot_box_contents_moved_go_out_of_scope(my_name: &String, has_allocation: bool) -> String {
    let hedge = if has_allocation { "" } else { ", if it has one," };
    format!(
        "{} goes out of scope. Its contents were moved out earlier, so the Box doesn't drop them; only its heap allocation{hedge} is freed.",
        styled_name_html(my_name)
    )
}

// A Box can be empty, refilled, replaced, or moved away on different paths.
// Only the value still present at the actual drop or overwrite is dropped.
pub fn event_dot_box_payload_conditional(my_name: &str, tested: bool, has_allocation: bool) -> String {
    let flag = if tested { " A runtime drop flag tracks whether the Box still holds its contents." } else { "" };
    let hedge = if has_allocation { "" } else { ", if it has one," };
    format!("{} goes out of scope. Its contents are dropped only if they are still in the Box. The Box's heap allocation{hedge} is freed here.{flag}", styled_name_html(my_name))
}

pub fn event_dot_box_maybe_moved_go_out_of_scope(my_name: &str, contents_need_drop: bool) -> String {
    let contents = if contents_need_drop { "Any contents still in the Box are dropped." }
        else { "Its contents may have been moved out above. They need no drop either way." };
    format!("{} goes out of scope. {contents} On paths where the Box is still here, its heap allocation, if it has one, is freed.", styled_name_html(my_name))
}

pub fn event_dot_box_paths_go_out_of_scope(my_name: &str) -> String {
    format!("{} goes out of scope. Whatever it still holds (if anything) is dropped here.", styled_name_html(my_name))
}

pub fn event_dot_owner_drop_at_reassign_box_paths(my_name: &str) -> String {
    format!("{} acquires ownership of a new resource. Whatever it still held (if anything) is dropped here.", styled_name_html(my_name))
}

pub fn event_dot_box_drop_if_try_returns(my_name: &str) -> String {
    format!("If the `?` here returns early, whatever {} still holds (if anything) is dropped here.", styled_name_html(my_name))
}

pub fn event_dot_box_remainder_drop_if_try_returns(my_name: &str) -> String {
    format!("If the `?` here returns early, the Box in {} is dropped, freeing its heap allocation if it has one.", styled_name_html(my_name))
}

// A struct whose fields were partly moved out goes out of scope. Rust
// drops only the fields that still hold a value (`dropped`); the
// moved-out ones (`moved`) are already gone, and the struct as a whole
// isn't dropped because it no longer holds a complete value. `dropped`
// lists only non-Copy fields (a Copy field has nothing to drop).
//
// `maybe_moved` (#395): fields moved out in some branches of a
// conditional above and not in others (a struct pattern in one `match`
// arm, a field moved in one branch of an `if`). Whether they're
// dropped here depends on the path, which Rust tracks with a runtime
// drop flag (same wording as `event_dot_go_out_of_scope_maybe_moved`).
// At least one of `moved` / `maybe_moved` is non-empty.
//
// `by_cond`: at least one of `maybe_moved` was moved out by a let-chain's
// condition (#281) or by a `let` whose or-pattern binds a name from
// different places (`let ((x, _) | (_, x)) = t;`, #597), which is no
// branch: "nothing above", not "no branch above" (true of the
// branch-moved ones too).
pub fn event_dot_struct_partial_go_out_of_scope(
    my_name: &String,
    moved: &[String],
    maybe_moved: &[String],
    dropped: &[String],
    // The struct has nothing to drop at all (#484): no "resource" talk.
    plain: bool,
    // A let-chain's condition, not only a branch, may have moved one of
    // `maybe_moved` (#281): "nothing above" instead of "no branch above".
    by_cond: bool,
    // A loop that moves one of `maybe_moved` on some time rounds only
    // may have moved it (#1031): whether it's dropped isn't down to
    // whether something above moved it, so "only if it still holds it".
    kept: bool,
    // A `Box` a field was moved out of (#602): Rust still frees the
    // box's heap allocation (none for a zero-sized payload, #1608).
    boxed: bool,
) -> String {
    const FREED: &str = " The Box's heap allocation, if it has one, is freed.";
    fn join(names: &[String]) -> (String, bool) {
        let fmt: Vec<String> = names.iter().map(|n| styled_name_html(n)).collect();
        let s = match fmt.len() {
            0 | 1 => fmt.concat(),
            n => format!("{} and {}", fmt[..n - 1].join(", "), fmt[n - 1]),
        };
        (s, names.len() > 1)
    }
    if plain {
        // Nothing here needs drop, so nothing is "dropped" whichever
        // fields moved (#484).
        let mut out = format!("{} goes out of scope.", styled_name_html(my_name));
        if !moved.is_empty() {
            let (moved_s, moved_plural) = join(moved);
            out.push_str(&format!(" {} {} moved out earlier.", moved_s, if moved_plural { "were" } else { "was" }));
        }
        if !maybe_moved.is_empty() {
            let (maybe_s, maybe_plural) = join(maybe_moved);
            if by_cond {
                out.push_str(&format!(" {} may have been moved out above.", maybe_s));
            } else {
                out.push_str(&format!(" {} {} moved out in at least one branch above.", maybe_s, if maybe_plural { "were" } else { "was" }));
            }
        }
        return out;
    }
    if !maybe_moved.is_empty() {
        let mut out = format!("{} goes out of scope.", styled_name_html(my_name));
        if !moved.is_empty() {
            let (moved_s, moved_plural) = join(moved);
            out.push_str(&format!(" {} {} moved out earlier.", moved_s, if moved_plural { "were" } else { "was" }));
        }
        let (maybe_s, maybe_plural) = join(maybe_moved);
        if kept && maybe_plural {
            out.push_str(&format!(
                " {} may have been moved out above, so each is dropped here only if it still holds \
                 its value (Rust tracks this with runtime drop flags).",
                maybe_s
            ));
        } else if kept {
            out.push_str(&format!(
                " {0} may have been moved out above, so it's dropped here only if {0} still holds \
                 it (Rust tracks this with a runtime drop flag).",
                maybe_s
            ));
        } else if by_cond {
            out.push_str(&format!(
                " {} may have been moved out above, so {} dropped here only if nothing above moved \
                 it (Rust tracks this with {}).",
                maybe_s,
                if maybe_plural { "each is" } else { "it's" },
                if maybe_plural { "runtime drop flags" } else { "a runtime drop flag" }
            ));
        } else if maybe_plural {
            out.push_str(&format!(
                " {} were moved out in some of the branches above; each is dropped here only if no \
                 branch above moved it (Rust tracks this with runtime drop flags).",
                maybe_s
            ));
        } else {
            out.push_str(&format!(
                " {} was moved out in at least one branch above, so it's dropped here only if no \
                 branch above moved it (Rust tracks this with a runtime drop flag).",
                maybe_s
            ));
        }
        if !dropped.is_empty() {
            let (dropped_s, dropped_plural) = join(dropped);
            out.push_str(&format!(" {} {} dropped.", dropped_s, if dropped_plural { "are" } else { "is" }));
        }
        if boxed { out.push_str(FREED); }
        return out;
    }
    let (moved_s, moved_plural) = join(moved);
    let rest = if dropped.is_empty() {
        String::from(if boxed { "no field is dropped" } else { "no resource is dropped" })
    } else {
        let (dropped_s, dropped_plural) = join(dropped);
        format!("only {} {} dropped", dropped_s, if dropped_plural { "are" } else { "is" })
    };
    format!(
        "{0} goes out of scope. {1} {2} moved out earlier, so {3}.{4}",
        styled_name_html(my_name),
        moved_s,
        if moved_plural { "were" } else { "was" },
        rest,
        if boxed { FREED } else { "" }
    )
}

// A union goes out of scope (#191). Rust never drops a union's fields:
// it can't know which field holds a value, so whatever is in a
// `ManuallyDrop` field is left alone (leaked unless dropped by hand).
// True even for a union with its own `Drop` impl, which runs but still
// doesn't drop the fields.
pub fn event_dot_union_go_out_of_scope(my_name: &String) -> String {
    format!(
        "{0} goes out of scope. A union's fields are never dropped automatically.",
        styled_name_html(my_name)
    )
}

// A union whose type has its own `Drop` impl goes out of scope (#1146):
// the impl runs, but the union's fields are still never dropped.
pub fn event_dot_union_drop_go_out_of_scope(my_name: &String) -> String {
    format!(
        "{0} goes out of scope. Its type implements Drop, so Drop::drop runs on it here, \
         but a union's fields are never dropped automatically.",
        styled_name_html(my_name)
    )
}

// A `MaybeUninit<T>` goes out of scope (#1146). Like a `ManuallyDrop<T>`
// it never drops the `T` inside it (it can't know whether it holds one).
pub fn event_dot_maybe_uninit_go_out_of_scope(my_name: &String) -> String {
    format!(
        "{0} goes out of scope. Nothing is dropped: a MaybeUninit never drops the value inside it automatically.",
        styled_name_html(my_name)
    )
}

// A `ManuallyDrop<T>` goes out of scope (#283). It never drops the `T`
// inside it: that only happens through `ManuallyDrop::drop` /
// `into_inner` / `take`, and otherwise the value is leaked.
pub fn event_dot_manually_drop_go_out_of_scope(my_name: &String) -> String {
    format!(
        "{0} goes out of scope. Nothing is dropped: a ManuallyDrop never drops the value inside it automatically.",
        styled_name_html(my_name)
    )
}

// `ManuallyDrop::drop(&mut md)`: the value inside `md` is dropped here,
// by hand.
pub fn event_dot_manually_drop_by_hand(my_name: &String) -> String {
    format!(
        "ManuallyDrop::drop drops the value inside {0} (by hand)",
        styled_name_html(my_name)
    )
}

pub fn state_manually_taken(name: &String, inner: &str, maybe: bool, copyable: bool) -> String {
    let name_html = styled_name_html(name);
    let wrapper = if copyable {
        format!("{} of type ManuallyDrop", state_full_privilege_copyable(name))
    } else {
        format!("{name_html} still holds its ManuallyDrop wrapper")
    };
    if copyable {
        // A Copy inner value is copied, not moved out: the wrapper's own copy stays usable.
        return format!(
            "{wrapper}. {} is Copy, so the unsafe ManuallyDrop::take call only copied it out; the wrapper still holds a usable copy.",
            styled_name_html(inner),
        );
    }
    let taken = if maybe { "may already have been taken out" } else { "was taken out" };
    format!(
        "{wrapper}. The {} {taken} by the unsafe ManuallyDrop::take call. The old contents must not be used or dropped again through the wrapper. The compiler does not track that the value was taken.",
        styled_name_html(inner),
    )
}

// State of a `ManuallyDrop` after `ManuallyDrop::drop`: it holds no
// resource, and using it again is undefined behaviour.
pub fn state_dropped_by_hand(my_name: &String) -> String {
    format!(
        "{0}'s value was dropped by hand; it must not be used again",
        styled_name_html(my_name)
    )
}

// A union that already holds a value is written to again (#191):
// `u.a = 5;`, `u.a = y;`, `u = U { .. };`. It reads like a plain
// assignment (2026-11-05 decision) plus the clause that states the
// no-drop fact. `is_copy` is whether the value written is Copy;
// `source` names the variable it was copied from, if any (a literal
// or call result has none).
pub fn event_dot_union_write(my_name: &String, is_copy: bool, source: Option<&String>) -> String {
    let head = match (is_copy, source) {
        (true, Some(from)) => event_dot_copyable_assign_copy(my_name, from),
        (true, None) => event_dot_copyable_assign(my_name),
        (false, _) => event_dot_acquire(my_name),
    };
    format!("{0}; writing to a union never drops its old contents", head)
}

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

// The parts of a parameter's argument its pattern doesn't bind (`P {
// name, .. }: P`, `(a, _): (String, String)`) stay in the parameter and
// are dropped when the function returns (#1181). `parts` are field paths.
pub fn param_rest_dropped(fn_name: &str, parts: &[String]) -> String {
    // A tuple element reads as Rust writes it (`.1`), a field by name.
    let names: Vec<String> = parts.iter()
        .map(|p| if p.starts_with(|c: char| c.is_ascii_digit()) { format!(".{}", p) } else { p.clone() })
        .map(|p| styled_name_html(&p))
        .collect();
    let (list, stays, verb) = match names.as_slice() {
        [one] => (one.clone(), "it stays", "is"),
        [init @ .., last] => (format!("{} and {}", init.join(", "), last), "they stay", "are"),
        [] => (String::new(), "it stays", "is"),
    };
    format!(
        "The pattern doesn't bind the argument's {0}, so {1} in the parameter and {2} dropped when {3} returns",
        list, stays, verb, styled_name_html(fn_name)
    )
}

// `fn f(_: String)`: the pattern binds no name, but f still owns the
// argument, in the column `my_name` (`(parameter)`), until it returns
// (#1243).
pub fn event_dot_unbound_param_init(my_name: &String, fn_name: &String) -> String {
    format!(
        "{0} is the value the caller passed to {1}. The parameter's pattern binds no name, but {1} owns the value until it returns",
        styled_name_html(my_name), styled_name_html(fn_name)
    )
}

// A field of a moved aggregate arrives with the whole MIR argument.
// Even a Copy field is not separately copied by the caller.
pub fn event_dot_param_part_moved_in(my_name: &String, arg: &String) -> String {
    format!("{0} comes from the caller as part of {1}, which is moved in as a whole", styled_name_html(my_name), styled_name_html(arg))
}

pub fn event_dot_owner_init_from_caller(my_name: &String) -> String {
    let my_name_fmt = styled_name_html(my_name);
    format!("{0} acquires ownership from the caller", my_name_fmt)
}

// A `ref` / `ref mut` binding of a by-value parameter (`fn f(ref s:
// String)`, `fn g((ref a, b): (String, i32))`). The caller's value was
// moved (or copied) into `f`, which owns it; the binding borrows that,
// so it mustn't say "from the caller" (#377).
pub fn event_dot_ref_init_own_param(my_name: &String, fn_name: &String, whole: bool, is_mut: bool, drops: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let fn_fmt = styled_name_html(fn_name);
    let kind = if is_mut { "a mutable" } else { "an immutable" };
    let what = if whole { "the value" } else { "part of the value" };
    let base = format!("{0} is {1} borrow of {2} passed to {3}, which {3} owns", my_name_fmt, kind, what, fn_fmt);
    // The borrowed value has no column, so its drop (with the
    // parameter, when `fn_name` returns) is stated here.
    if drops {
        format!("{}; {} is dropped when {} returns", base, if whole { "that value" } else { "that part" }, fn_fmt)
    } else {
        base
    }
}

// A reference field of a struct bound by a pattern (`if let Some(x) =
// o`, `x.part: &str`). It holds whatever reference the matched value
// held; what that borrows isn't tracked at the pattern, so the message
// doesn't name a lender, and never says "owns" (#352).
pub fn event_dot_ref_init_in_pattern(my_name: &String, bound: &String, is_mut: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let bound_fmt = styled_name_html(bound);
    let kind = if is_mut { "a mutable" } else { "an immutable" };
    format!("{0} holds {1} reference (it came with the value matched into {2})", my_name_fmt, kind, bound_fmt)
}

// The column of a by-value parameter's value that a `ref` binding
// borrows (`fn f(ref s: String)`, #691): the caller's argument was moved
// into `f`, which owns it until it returns.
pub fn event_dot_param_value_init(my_name: &String, fn_name: &String, whole: bool) -> String {
    format!(
        "{0} is {2} the value the caller passed to {1}. {1} owns it, and a ref binding borrows it",
        styled_name_html(my_name), styled_name_html(fn_name), if whole { "" } else { "part of" }
    ).replace("  ", " ")
}

// `let m = MAX;` / `m = MAX;` with a Copy constant (#690): a constant
// has no place in memory of its own; each use of it is a new copy of
// its value.
pub fn event_dot_copy_of_const(my_name: &String, constant: &String) -> String {
    format!("{0} is initialized with a copy of the constant {1}", styled_name_html(my_name), styled_name_html(constant))
}

pub fn event_dot_assign_copy_of_const(my_name: &String, constant: &String) -> String {
    format!("{0} is assigned a copy of the constant {1}", styled_name_html(my_name), styled_name_html(constant))
}

// A `static` item's column (#690), at the start and at the end of the
// function that uses it: a static is one place in memory that exists
// for the whole run of the program, so the function neither creates
// nor drops it.
pub fn event_dot_static(my_name: &String) -> String {
    format!("{0} is a static: it lives for the whole program and is never dropped", styled_name_html(my_name))
}

// A reference function parameter receives a borrow from the caller.
// Mirror message to `event_dot_owner_init_from_caller` for the ref
// side: makes it clear that the lender lives outside this fn scope.
pub fn event_dot_ref_init_from_caller(my_name: &String, is_mut: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    if is_mut {
        format!("{0} is a mutable borrow from the caller", my_name_fmt)
    } else {
        format!("{0} is an immutable borrow from the caller", my_name_fmt)
    }
}

// Reassignment drops the previous resource (owned, non-Copy) AND
// acquires a new one — both happen on the same line. The drop dot
// is drawn on top of the regular Acquire dot at the same position,
// so this tooltip is the only one a user can hover; it has to
// communicate both events.
pub fn event_dot_replace_at_place(place: &str) -> String {
    format!("The old value at {} is dropped and the replacement is stored there", styled_name_html(place))
}

pub(crate) fn after_index_check(title: &str) -> String {
    format!("{}. This effect occurs only if indexing succeeds. An out-of-bounds index panics first", title.trim_end_matches('.'))
}

pub(crate) fn indexed_assignment_arrow(event: &ExternalEvent, from: &ResourceTy, to: &ResourceTy, title: &str) -> String {
    let source = styled_name_html(&from.name());
    let destination = styled_name_html(&to.name());
    let store = format!("The replacement is stored at {destination} only if indexing succeeds. An out-of-bounds index panics before the store");
    match event {
        ExternalEvent::Move { .. } if matches!(from, ResourceTy::Value(r) if r.is_fn()) =>
            format!("The result of {source} is evaluated before indexing. {store}"),
        ExternalEvent::Move { .. } => format!("{source} is moved into a temporary before indexing. {store}"),
        ExternalEvent::Copy { .. } => {
            let copy = if from.extract_rap().is_some_and(|rap| rap.is_fn()) {
                "the copy".into()
            } else {
                format!("the copy of {source}")
            };
            format!("The replacement is evaluated before indexing. If indexing succeeds, {copy} is stored at {destination}. An out-of-bounds index panics before the store")
        }
        ExternalEvent::StaticBorrow { is_reborrow, .. } | ExternalEvent::MutableBorrow { is_reborrow, .. } => {
            let kind = if matches!(event, ExternalEvent::MutableBorrow { .. }) { "mutable" } else { "shared" };
            let created = if *is_reborrow {
                format!("A {kind} reference is reborrowed through {source}")
            } else {
                format!("A {kind} reference to {source} is formed")
            };
            format!("{created} before indexing. It is stored in the indexed destination only if indexing succeeds. An out-of-bounds index panics before the store")
        }
        _ => after_index_check(title),
    }
}

pub fn event_dot_owner_drop_at_reassign(my_name: &String, note: &str) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let (holds, rest) = split_drop_note(note);
    format!(
        "{0} acquires ownership of a new resource; its previous resource{1} is dropped{2}",
        my_name_fmt, holds, rest
    )
}

// Reassignment after a conditional that moved the variable on some
// paths only (#335): like the scope end of such a variable
// (`event_dot_go_out_of_scope_maybe_moved`), the old value is dropped
// only if it's still there, which Rust decides at runtime.
// `by_cond`: a let-chain's condition, not only a branch, may have moved
// it (#281): see `moved_above`.
// `note`: what else the drop drops, or an Rc's count note (#542, #679).
pub fn event_dot_owner_drop_at_reassign_maybe_moved(my_name: &String, note: &str, by_cond: bool) -> String {
    let (holds, rest) = split_drop_note(note);
    format!(
        "{0} acquires ownership of a new resource. Its previous resource{1} is dropped{2} here only if \
         {3} moved it (Rust tracks this with a runtime drop flag).",
        styled_name_html(my_name), holds, rest, moved_above(by_cond)
    )
}

// `b = Box::new(…)` after the old Box's whole contents were moved out
// (`let s = *b;`): the old contents aren't the Box's to drop any more,
// even when the payload has size zero (#1145, #1608). (Starts ". Its
// previous", so it subsumes the line's plain acquire.)
pub fn event_dot_owner_drop_at_reassign_box_contents_moved(my_name: &String) -> String {
    format!(
        "{} acquires ownership of a new resource. Its previous contents were moved out earlier, \
         so the previous Box doesn't drop them; only its heap allocation, if it has one, is freed here.",
        styled_name_html(my_name)
    )
}

// `*b = v` on a Box whose old contents were moved out before (`let w =
// *b;`, #928): `maybe` None when they were moved on every path (nothing
// is dropped), `Some(by_cond)` when on some paths only (a drop flag
// decides). This writes into the existing Box. `holds`: the
// Box's `Owner::holds` (`the String it holds`).
pub fn event_dot_box_contents_write_after_move(deref_name: &String, holds: Option<&str>, maybe: Option<(bool, bool)>) -> String {
    let ty = holds.and_then(|h| h.strip_suffix(" it holds")).and_then(|t| t.strip_prefix("the "));
    let what = ty.map_or_else(|| String::from("contents"), escape_tooltip_name);
    let plural = ty.is_none();
    let rest = match maybe {
        None => format!(
            "Its previous {} {} moved out earlier, so nothing is dropped.",
            what, if plural { "were" } else { "was" }
        ),
        Some((_, false)) => format!(
            "Its previous {} {} dropped here if still initialized.",
            what, if plural { "are" } else { "is" }
        ),
        Some((by_cond, true)) => format!(
            "Its previous {} {} dropped here only if {} moved {} out (Rust tracks this with a runtime drop flag).",
            what, if plural { "are" } else { "is" }, moved_above(by_cond), if plural { "them" } else { "it" }
        ),
    };
    format!("A value is stored at {}. {}", styled_name_html(deref_name), rest)
}

// Scope end of a Box whose contents need no drop (`Box<P>`, P with no
// drop glue) and were moved out in some branches only (#929): nothing of
// the contents needs dropping on any path; the Box's heap allocation (if
// any: a zero-sized payload has none, #1608) is freed on every path.
pub fn event_dot_go_out_of_scope_box_plain_contents_maybe_moved(my_name: &str) -> String {
    format!(
        "{} goes out of scope. Its contents may have been moved out above; they need no drop either way. \
         The Box's heap allocation, if it has one, is freed here.",
        styled_name_html(my_name)
    )
}

/// Who may have moved a maybe-moved variable, for the drop-flag
/// wording: "no branch above", or, when a let-chain's condition may have
/// moved it before failing (#281), "nothing above".
pub fn moved_above(by_cond: bool) -> &'static str {
    if by_cond { "nothing above" } else { "no branch above" }
}

// Reassigning a struct or tuple some of whose parts were moved out
// before (#628): like its scope end (`event_dot_struct_partial_go_out_of_scope`),
// only the parts still there are dropped, those moved on some paths
// only by a drop flag ("nothing above" after a `let`'s or-pattern,
// "no branch above" after a branch, #597). "Its previous t.0" names
// the old value's part, not the new one.
pub fn event_dot_struct_drop_at_reassign_partial(my_name: &String, parts: &crate::svg_generator::data::ReassignParts) -> String {
    if let Some(previous) = parts.previous_option {
        let explanation = match previous {
            crate::facts::PreviousOption::NoneOnAllPaths => "The previous value was None, which carries no payload.",
            crate::facts::PreviousOption::NoneOrMoved => "Either the place still held None or its value was moved out. There is no payload to drop.",
        };
        return format!("{} acquires ownership of a new resource. {explanation}", styled_name_html(my_name));
    }
    fn join(names: &[String]) -> (String, bool) {
        let fmt: Vec<String> = names.iter().map(|n| styled_name_html(n)).collect();
        let s = match fmt.len() {
            0 | 1 => fmt.concat(),
            n => format!("{} and {}", fmt[..n - 1].join(", "), fmt[n - 1]),
        };
        (s, names.len() > 1)
    }
    if parts.box_parts && parts.moved.is_empty() && parts.maybe_moved.is_empty() && parts.dropped.is_empty() {
        let mut out = if let Some(payload) = &parts.box_payload {
            format!("{} acquires ownership of a new resource. The old Box drops {} if the earlier path left it initialized.",
                styled_name_html(my_name), escape_tooltip_name(payload))
        } else {
            event_dot_owner_drop_at_reassign_box_paths(my_name)
        };
        let hedge = if parts.box_has_allocation { "" } else { ", if it had one" };
        out.push_str(&format!("&lt;br&gt;The old Box frees its heap allocation{hedge}."));
        if parts.flag {
            out.push_str(" A runtime drop flag tracks whether the previous contents still need to be dropped.");
        }
        return out;
    }
    let mut out = format!("{} acquires ownership of a new resource.", styled_name_html(my_name));
    let not_refilled: Vec<_> = parts.maybe_moved.iter().filter(|n| !parts.refilled.contains(n)).cloned().collect();
    if parts.other_drops {
        out.push_str(" Rust drops the initialized parts of its previous value.");
        if parts.flag {
            out.push_str(" A runtime drop flag tracks which parts still need to be dropped.");
        }
    }
    for field in &parts.refilled {
        out.push_str(&format!(" Its previous {} was moved out earlier. A replacement {} is dropped here only on paths that refilled it.",
            styled_name_html(field), styled_name_html(field)));
    }
    if !parts.refilled.is_empty() && parts.flag && !parts.other_drops && not_refilled.is_empty() {
        out.push_str(" A runtime drop flag tracks whether the field still needs to be dropped.");
    }
    if parts.box_parts {
        let hedge = if parts.box_has_allocation { "" } else { ", if it had one" };
        out.push_str(&format!(" The old Box frees its heap allocation{hedge}."));
    }
    if parts.moved.is_empty() && not_refilled.is_empty() {
        if !parts.dropped.is_empty() {
            let (names, plural) = join(&parts.dropped);
            out.push_str(&format!(" Its previous {} {} dropped.", names, if plural { "are" } else { "is" }));
        }
        return out;
    }
    let (moved_s, moved_plural) = join(&parts.moved);
    let (dropped_s, dropped_plural) = join(&parts.dropped);
    if not_refilled.is_empty() && !parts.other_drops && parts.refilled.is_empty() && !parts.box_parts {
        let moved = if moved_plural { "were" } else { "was" };
        if parts.empty {
            out.push_str(&format!(" Its previous {moved_s} {moved} moved out of this slot before the store. The store drops nothing in {}'s old slot.",
                styled_name_html(my_name)));
        } else if parts.dropped.is_empty() {
            out.push_str(&format!(" Its previous {moved_s} {moved} moved out earlier. The previous value needs no further drop at this store."));
        } else {
            out.push_str(&format!(" Its previous {moved_s} {moved} moved out earlier, so only its previous {} {} dropped.",
                dropped_s, if dropped_plural { "are" } else { "is" }));
        }
        return out;
    }
    if !parts.moved.is_empty() {
        out.push_str(&format!(" Its previous {} {} moved out earlier.", moved_s, if moved_plural { "were" } else { "was" }));
    }
    if !not_refilled.is_empty() {
        if !parts.flag || parts.other_drops {
            let (fields, plural) = join(&not_refilled);
            out.push_str(&format!(" Its previous {} may have been moved out. Rust drops {} when still initialized.",
                fields, if plural { "each of them" } else { "it" }));
        } else {
            let (maybe_s, maybe_plural) = join(&not_refilled);
            out.push_str(&match (parts.by_cond, maybe_plural) {
                (true, true) => format!(
                    " Its previous {} may have been moved out above, so each is dropped here only if nothing above \
                     moved it (Rust tracks this with runtime drop flags).", maybe_s),
                (true, false) => format!(
                    " Its previous {} may have been moved out above, so it's dropped here only if nothing above \
                     moved it (Rust tracks this with a runtime drop flag).", maybe_s),
                (false, true) => format!(
                    " Its previous {} were moved out in some of the branches above; each is dropped here only if no \
                     branch above moved it (Rust tracks this with runtime drop flags).", maybe_s),
                (false, false) => format!(
                    " Its previous {} was moved out in at least one branch above, so it's dropped here only if no \
                     branch above moved it (Rust tracks this with a runtime drop flag).", maybe_s),
            });
        }
    }
    if !parts.dropped.is_empty() {
        out.push_str(&format!(" Its previous {} {} dropped.", dropped_s, if dropped_plural { "are" } else { "is" }));
    }
    out
}

// A call's result that nothing takes ownership of is a temporary; Rust
// drops it when its statement (or other temporary scope) ends (#457).
// The two dots of its column: where it comes into being, and the drop.
pub fn event_dot_unbound_temporary_acquire(from_name: &String) -> String {
    format!(
        "A temporary holds the value that {0}. Rust drops it as soon as its statement (or enclosing expression) is done",
        temporary_source(from_name)
    )
}

pub fn event_dot_loop_iterator_acquire(from_name: &String) -> String {
    format!(
        "A temporary holds the iterator that {}. The iterator lives through the loop and is dropped when the loop exits",
        temporary_source(from_name)
    )
}

// "make returns", "the vec! macro produces", "the literal P { .. }
// builds": where an unbound temporary's value comes from. The column
// it comes from is a fn's, a std macro's (`vec!`) or a literal's
// (`P { .. }`, `(..)`, `[..]`) (#469).
fn temporary_source(from_name: &String) -> String {
    if from_name.ends_with('!') {
        format!("the {0} macro produces", styled_name_html(from_name))
    } else if from_name.ends_with(" { .. }") || from_name == "(..)" || from_name == "[..]" {
        format!("the literal {0} builds", styled_name_html(from_name))
    } else {
        format!("{0} returns", styled_name_html(from_name))
    }
}

// An unbound temporary that something is moved out of before it is
// dropped (#469): a field (`let s = make_p().name;`) or what a pattern
// binds by value (`match make() { Some(s) => .. }`). Nothing takes the
// rest, which is dropped with the temporary; the drop says when.
pub fn event_dot_unbound_temporary_part_acquire(from_name: &String, part: &TempPart) -> String {
    temporary_part_acquire(temporary_source(from_name), part)
}

// The same for the value a constructor builds when a pattern takes it
// apart (`match Some(make()) { Some(s) if .. => .., _ => .. }`, #807):
// from what the call making its payload returns, if there is one.
pub fn event_dot_ctor_temporary_part_acquire(from_name: Option<&String>, part: &TempPart) -> String {
    let source = match from_name {
        Some(f) => format!("is built from what {}", temporary_source(f)),
        None => "the constructor builds".to_owned(),
    };
    temporary_part_acquire(source, part)
}

// "A temporary holds the value that {source}, ...".
fn temporary_part_acquire(source: String, part: &TempPart) -> String {
    match part {
        TempPart::Field(f) => format!(
            "A temporary holds the value that {0}. Its field {1} is moved out of it; nothing takes the rest, so Rust drops the temporary, and what is left in it, as soon as its statement (or enclosing expression) is done",
            source, styled_name_html(f)
        ),
        // `(z, make_q().name)` as an `if let` / `match` scrutinee (#1350).
        TempPart::TupleField(f, tuple) => format!(
            "A temporary holds the value that {0}. Its field {1} is moved out of it, into the temporary tuple {2}; nothing takes the rest, which is dropped with the temporary",
            source, styled_name_html(f), styled_name_html(tuple)
        ),
        // `P { n: 1, ..make_p() }` (#605).
        TempPart::UpdateBase(fs) => format!(
            "A temporary holds the value that {0}. The struct update `..` moves {1} out of it, into the struct being built; nothing takes the rest, so Rust drops the temporary, and what is left in it, as soon as its statement (or enclosing expression) is done",
            source, its_fields(fs)
        ),
        TempPart::Match(None) => format!(
            "A temporary holds the value that {0}, for the match to inspect. The pattern of the arm that runs can move parts of it into its bindings; what is left in it is dropped with the temporary after the match",
            source
        ),
        // `match make_p().name { .. }` (#605).
        TempPart::Match(Some(f)) => format!(
            "A temporary holds the value that {0}, for the match to inspect its field {1}. The pattern of the arm that runs can move that field, or parts of it, into its bindings; what is left in the temporary is dropped with it after the match",
            source, styled_name_html(f)
        ),
        // `let (a, _) = pair();` (#623): the pattern can't fail.
        TempPart::Let(None) => format!(
            "A temporary holds the value that {0}, for the `let` pattern to take apart. The pattern moves parts of it into its bindings; nothing takes the rest, so Rust drops the temporary, and what is left in it, at the end of the statement",
            source
        ),
        TempPart::Let(Some(f)) => format!(
            "A temporary holds the value that {0}, for the `let` pattern to take its field {1} apart. The pattern moves parts of that field into its bindings; nothing takes the rest, so Rust drops the temporary, and what is left in it, at the end of the statement",
            source, styled_name_html(f)
        ),
        // `(m, _) = pair();` (#625).
        TempPart::Assign(None) => format!(
            "A temporary holds the value that {0}, for the destructuring assignment to take apart. It moves parts of it to the places on the left; nothing takes the rest, so Rust drops the temporary, and what is left in it, before those places get their new values",
            source
        ),
        TempPart::Assign(Some(f)) => format!(
            "A temporary holds the value that {0}, for the destructuring assignment to take its field {1} apart. It moves parts of that field to the places on the left; nothing takes the rest, so Rust drops the temporary, and what is left in it, before those places get their new values",
            source, styled_name_html(f)
        ),
        TempPart::IfLet(None) | TempPart::WhileLet(None) | TempPart::LetElse(None) | TempPart::LetChain(None) => format!(
            "A temporary holds the value that {0}, for the {1} to match against. If the pattern matches, it moves parts of it into its bindings; what is left in it (all of it, if the pattern doesn't match) is dropped with the temporary",
            source, let_kind(part)
        ),
        TempPart::IfLet(Some(f)) | TempPart::WhileLet(Some(f)) | TempPart::LetElse(Some(f)) | TempPart::LetChain(Some(f)) => format!(
            "A temporary holds the value that {0}, for the {1} to match its field {2} against. If the pattern matches, it can move that field, or parts of it, into its bindings; what is left in the temporary (all of it, if the pattern doesn't match) is dropped with it",
            source, let_kind(part), styled_name_html(f)
        ),
    }
}

// On the first dot of a `ref` / `ref mut` binding into a tuple
// scrutinee's element (`a` in `(Some(ref a), _)` on `(x, y)`, #1363): it
// borrows the part of the temporary tuple that holds x's value, not x,
// whose value was moved into the tuple (#580); the tuple has no column.
pub fn approx_note_tuple_elem_borrow(name: &str, var: &str, tuple: &str, mutable: bool) -> String {
    let tuple = if tuple.is_empty() { "the temporary tuple".to_owned() } else { format!("the temporary tuple {}", styled_name_html(tuple)) };
    format!(
        "({0} {1} borrows the part of {2} that holds {3}'s value; the tuple has no column, so no arrow shows this borrow.)",
        styled_name_html(name), if mutable { "mutably" } else { "immutably" }, tuple, styled_name_html(var)
    )
}

// "`if let`", "`while let`", "`let`-`else`".
fn let_kind(part: &TempPart) -> &'static str {
    match part {
        TempPart::WhileLet(_) => "`while let`",
        TempPart::LetElse(_) => "`let`-`else`",
        TempPart::LetChain(_) => "`let` in this let chain",
        _ => "`if let`",
    }
}

// "its field a", "its fields a and b", "its fields a, b and c".
fn its_fields(fs: &[String]) -> String {
    let names: Vec<String> = fs.iter().map(|n| styled_name_html(n)).collect();
    match names.as_slice() {
        [one] => format!("its field {}", one),
        [rest @ .., last] => format!("its fields {} and {}", rest.join(", "), last),
        [] => "its fields".to_owned(),
    }
}

// The move out of such a temporary, on its column.
// `empties`: a pattern's bindings took everything in it that needs drop
// (this move is the last of them, #1386).
pub fn temporary_alternative_remainder(name: &String) -> String {
    format!("Depending on which alternative matched, {} either has nothing left to drop or still owns part of its value", styled_name_html(name))
}

pub fn event_dot_move_out_of_temporary(my_name: &String, to_name: &String, part: &TempPart, effect: Option<&super::data::TempMoveDisplay>) -> String {
    let after = effect.map(|e| e.value);
    match part {
        TempPart::Field(f) => format!("{0}'s field {1} is moved to {2}", styled_name_html(my_name), styled_name_html(f), styled_name_html(to_name)),
        // `let q = P { n: 1, ..make_p() };`: a field of the base goes to
        // the field of the same name (`q.name`, #605).
        TempPart::UpdateBase(_) => {
            let f = to_name.rsplit('.').next().unwrap_or(to_name).to_owned();
            format!("The struct update `..` moves {0}'s field {1} to {2}", styled_name_html(my_name), styled_name_html(&f), styled_name_html(to_name))
        }
        _ if after == Some(crate::facts::TempValue::Conditional) => format!(
            "The pattern moves a value from {0} into {1}. {2}",
            styled_name_html(my_name), styled_name_html(to_name), temporary_alternative_remainder(my_name)
        ),
        _ if after == Some(crate::facts::TempValue::Empty) && effect.and_then(|e| e.field.as_deref()) != Some("") => {
            let field = effect.and_then(|e| e.field.as_ref()).map_or_else(
                || format!("a value from {}", styled_name_html(my_name)),
                |f| format!("field {} of {}", styled_name_html(f), styled_name_html(my_name)));
            format!("The pattern moves {field} into {}. Nothing that needs dropping is left in {}", styled_name_html(to_name), styled_name_html(my_name))
        }
        _ if after == Some(crate::facts::TempValue::Empty) => format!(
            "The pattern moves what {0} holds into {1}; nothing that needs dropping is left in {0}",
            styled_name_html(my_name), styled_name_html(to_name)
        ),
        TempPart::Match(_) | TempPart::IfLet(_) | TempPart::WhileLet(_) | TempPart::LetChain(_)
            if matches!(after, Some(crate::facts::TempValue::Remaining | crate::facts::TempValue::Whole)) =>
            format!("The pattern moves part of {0}'s value into {1}; {0} keeps the rest", styled_name_html(my_name), styled_name_html(to_name)),
        // A destructuring assignment's (`(m, _) = pair();`, #625) or a
        // `let` / `let`-`else` pattern's temporary isn't split
        // (its column stays on the enclosing timeline).
        TempPart::Assign(_) => format!("The assignment moves part of {0}'s value to {1}", styled_name_html(my_name), styled_name_html(to_name)),
        _ => format!("The pattern moves {0}'s value, or part of it, into {1}", styled_name_html(my_name), styled_name_html(to_name)),
    }
}

// A variable moved into an unbound temporary (`vec![s];`, `let _ = P {
// name: t, n: 1 };`): the variable's value is now the temporary's, and
// is dropped with it (#570). When a pattern moves parts of the
// temporary out (`moved_on`: `if let P { a: Some(s), .. } = (P { a: x,
// .. })`), the column's other dots say what is left and when it is
// dropped (#955).
pub fn event_dot_unbound_temporary_takes(from_name: &String, moved_on: bool) -> String {
    if moved_on {
        return format!("This temporary takes the value of {0}, which is moved into it", styled_name_html(from_name));
    }
    format!(
        "This temporary takes the value of {0}, which is moved into it. Rust drops the temporary as soon as its statement (or enclosing expression) is done",
        styled_name_html(from_name)
    )
}

// A call's result moved into the value a constructor builds (`Some(make());`)
// and nothing binds that value (#783).
pub fn event_dot_unbound_temporary_takes_result(from_name: &String) -> String {
    format!(
        "This temporary takes the value that {0}, which is moved into it. Rust drops the temporary as soon as its statement (or enclosing expression) is done",
        temporary_source(from_name)
    )
}

// The drop of a temporary that a `let` borrowed (#400): its column has
// the same label as an unbound temporary's, so the tooltip says why it
// is dropped here and not at the end of its statement.
pub fn event_dot_temporary_go_out_of_scope(my_name: &String) -> String {
    format!(
        "{0} goes out of scope at the end of the block: a let borrowed it, so it was kept alive past the end of its statement. It is dropped here.",
        styled_name_html(my_name)
    )
}

// The same temporary dropped where an early exit leaves its block
// (`return`, `break`, `continue`, a panic: #553), so "at the end of
// the block" would be false.
pub fn event_dot_extended_temporary_drop(my_name: &String, when: &String) -> String {
    format!(
        "{0} goes out of scope {1}: a let borrowed it, so it lived past its statement. It is dropped here.",
        styled_name_html(my_name), when
    )
}

// The same for a temporary a `let` extends through a branch, which only
// that branch made (#1397, #1436): a drop flag decides.
pub fn event_dot_extended_temporary_drop_made(my_name: &String, when: &String, made_at: Option<usize>, flag: bool) -> String {
    let flag_clause = if flag { " (Rust tracks this with a runtime drop flag)" } else { "" };
    format!(
        "{0} goes out of scope {1}: a let borrowed it, so it lived past its statement. It \
         is dropped here only if {2}{flag_clause}.",
        styled_name_html(my_name), when, temp_made_in(made_at)
    )
}

// Its drop at a `?` (#1436).
pub fn event_dot_temp_drop_if_try_returns_made(my_name: &String, made_at: Option<usize>, flag: bool) -> String {
    let flag_clause = if flag { " (Rust tracks this with a runtime drop flag)" } else { "" };
    format!(
        "If the `?` here returns early, {0} \
         is dropped if {1}{flag_clause}. If the `?` succeeds, \
         nothing happens to {0} here.",
        styled_name_html(my_name), temp_made_in(made_at)
    )
}

pub fn event_dot_temporary_drop(ty: &String, when: &String, literal: bool, assign: bool) -> String {
    if literal && assign {
        // `(a, _) = (m, n);` (#1387): rustc lowers it to `{ let (lhs, _)
        // = (m, n); a = lhs; }`, so the temporary goes first.
        return format!(
            "This temporary {0}, built by the literal on the right of the destructuring assignment, is dropped as soon as the assignment has taken it apart (before the places on the left get their new values), and with it whatever the pattern didn't assign to a place",
            styled_name_html(ty)
        );
    }
    if literal {
        // `let (x, _) = (m, n);`: m went into x, n stayed in the literal.
        return format!(
            "This temporary {0}, built by the literal on the right of the let, is dropped {1}. What the pattern didn't bind by value stays in it and is dropped with it",
            styled_name_html(ty), when
        );
    }
    format!(
        "This temporary {0} is dropped {1}",
        styled_name_html(ty), when
    )
}

// The drop of an unbound temporary that something was moved out of
// (#469): what is left in it goes with it. Whether anything that needs
// dropping is left can depend on the path taken (the arm that ran), so
// this doesn't claim a resource is dropped.
pub fn event_dot_temporary_part_drop(ty: &String, when: &String, part: &TempPart, flag: bool) -> String {
    match part {
        TempPart::Match(field) if flag => {
            let rest = field.as_ref().map_or_else(|| "whatever that arm's pattern didn't move out of it".to_owned(),
                |f| format!("everything left except what that arm's pattern moved out of its field {}", styled_name_html(f)));
            format!("This temporary {} goes out of scope {}, after the arm that ran. Rust drops {rest} if anything still needs dropping", styled_name_html(ty), when)
        }
        TempPart::Field(f) => format!(
            "This temporary {0} is dropped {1}, and with it everything in it but its field {2}, which was moved out of it",
            styled_name_html(ty), when, styled_name_html(f)
        ),
        TempPart::TupleField(f, tuple) => format!(
            "This temporary {0} is dropped {1}, and with it everything in it but its field {2}, which was moved into the temporary tuple {3}: if no pattern takes {2} out of the tuple, it is dropped with the tuple, at the same time",
            styled_name_html(ty), when, styled_name_html(f), styled_name_html(tuple)
        ),
        TempPart::UpdateBase(fs) => format!(
            "This temporary {0} is dropped {1}, and with it everything in it but {2}, which the struct update moved out of it",
            styled_name_html(ty), when, its_fields(fs)
        ),
        TempPart::Match(None) => format!(
            "This temporary {0} is dropped {1}, after the arm that ran, and with it whatever that arm's pattern didn't move out of it",
            styled_name_html(ty), when
        ),
        TempPart::Match(Some(f)) => format!(
            "This temporary {0} is dropped {1}, after the arm that ran, and with it everything in it but what that arm's pattern moved out of its field {2}",
            styled_name_html(ty), when, styled_name_html(f)
        ),
        TempPart::Assign(None) => format!(
            "This temporary {0} is dropped {1}, and with it whatever the assignment didn't move out of it",
            styled_name_html(ty), when
        ),
        TempPart::Assign(Some(f)) => format!(
            "This temporary {0} is dropped {1}, and with it everything in it but what the assignment moved out of its field {2}",
            styled_name_html(ty), when, styled_name_html(f)
        ),
        TempPart::Let(None) => format!(
            "This temporary {0} is dropped {1}, and with it whatever the pattern didn't move out of it",
            styled_name_html(ty), when
        ),
        TempPart::Let(Some(f)) => format!(
            "This temporary {0} is dropped {1}, and with it everything in it but what the pattern moved out of its field {2}",
            styled_name_html(ty), when, styled_name_html(f)
        ),
        // One path of a temporary forked at an `if let` (#1360, #1386):
        // the matched block's end, where the pattern did match.
        TempPart::IfLet(_) | TempPart::LetChain(_) if when.contains("(its pattern matched)") || when.contains("the block its let chain matched ends") => {
            format!("This temporary {0} is dropped {1}, and with it {2}", styled_name_html(ty), when, what_pattern_left(part))
        }
        // The other: a lone `if let` whose pattern didn't match moved
        // nothing out of it.
        TempPart::IfLet(_) if !when.contains(", or ") && (when.starts_with("before the `else` block") || when.starts_with("when the pattern of this `if let` doesn't match")) => format!(
            "This temporary {0} is dropped {1}, and with it everything in it: the pattern didn't match, so it moved nothing out",
            styled_name_html(ty), when
        ),
        TempPart::IfLet(_) | TempPart::WhileLet(_) | TempPart::LetElse(_) | TempPart::LetChain(_) => format!(
            "This temporary {0} is dropped {1}, and with it {2} (all of it, if the pattern didn't match)",
            styled_name_html(ty), when, what_pattern_left(part)
        ),
    }
}

// What a pattern that matched leaves in the temporary of an `if let` /
// `while let` / `let`-`else` / let-chain scrutinee (`part`).
fn what_pattern_left(part: &TempPart) -> String {
    match part {
        TempPart::IfLet(Some(f)) | TempPart::WhileLet(Some(f)) | TempPart::LetElse(Some(f)) | TempPart::LetChain(Some(f)) =>
            format!("everything in it but what the pattern moved out of its field {}", styled_name_html(f)),
        _ => "whatever the pattern didn't move out of it".to_owned(),
    }
}

pub fn reassign_to_none(name: &str, title: String) -> String {
    let name = styled_name_html(name);
    match title.strip_prefix(&format!("{name} acquires ownership of a new resource")) {
        Some(drop) => format!("{name} is assigned None, which holds no payload{}", drop.replace("previous resource", "previous value")),
        None => title,
    }
}

/// Whether `acquire` is the plain "acquires ownership of a resource" line
/// that `reassign` (`event_dot_owner_drop_at_reassign`) already says, for
/// the same variable, with more (#506, #519). `*b = (..)` on a Box drawn
/// as its payload's part columns says it of `*b` (#893): the Box's own
/// "b acquires ownership of a resource" on that dot adds nothing either.
pub fn reassign_subsumes_acquire(reassign: &str, acquire: &str) -> bool {
    if let Some(rest) = reassign.strip_prefix(SPAN_BEGIN).and_then(|r| r.strip_prefix('*')) {
        if reassign_subsumes_acquire(&format!("{}{}", SPAN_BEGIN, rest), acquire) {
            return true;
        }
    }
    // "…; its previous resource is dropped" (a holds note, #542, sits
    // before "is dropped" and an Rc / Arc / Weak's drop note after it,
    // #373), or ". Its previous t.0 …" / ". Its previous resource is
    // dropped here only if …" (#335, #628).
    let Some(name) = acquire.strip_suffix(" acquires ownership of a resource") else {
        // `s = r?;` (#652): r's dot says s gets what's inside it.
        return reassign.split_once(" acquires ownership of a new resource; its previous resource")
            .is_some_and(|(name, tail)| (tail.starts_with(" is dropped") || tail.starts_with(" (including "))
                && acquire.strip_prefix(name).is_some_and(|rest| rest.starts_with(" acquires ownership of the resource the `?` takes out of ")));
    };
    if reassign.strip_prefix(name).is_some_and(|r| r.starts_with(" is assigned None, which holds no payload")) { return true; }
    reassign == skipped_reassignment(name) || reassign.strip_prefix(name)
        .and_then(|rest| rest.strip_prefix(" acquires ownership of a new resource"))
        .is_some_and(|rest| {
            rest.strip_prefix("; its previous resource")
                .is_some_and(|tail| tail.starts_with(" is dropped") || tail.starts_with(" (including "))
                || rest.starts_with(". Its previous ")
                || rest.starts_with(". Rust drops the initialized parts")
                // A re-boxed Box's path-dependent drop (#1220).
                || rest.starts_with(". Whatever it still held ")
        })
}

/// `r = loop { if c { break a; } else { break b; } };` (#561, #586):
/// the reassignment's line (`acquire` and `reassign` are on one dot)
/// and the receiver's "acquires ownership of a resource (from whichever
/// break ended the loop)" say one thing: "r acquires ownership of a new
/// resource (from whichever break ended the loop); its previous
/// resource is dropped". `None` unless `acquire` is that line, for the
/// variable `reassign` is about.
pub fn reassign_with_break_alt(reassign: &str, acquire: &str) -> Option<String> {
    const NEW: &str = " acquires ownership of a new resource";
    [break_alt_receiver_suffix(), break_alt_block_receiver_suffix()].into_iter().find_map(|suffix| {
        let name = acquire.strip_suffix(&format!(" acquires ownership of a resource{}", suffix))?;
        let rest = reassign.strip_prefix(name)?.strip_prefix(NEW)?;
        Some(format!("{name}{NEW}{}{rest}", suffix))
    })
}

// A drop of an `Rc` / `Arc` / `Weak` doesn't necessarily free the value
// it points to: it lowers a count, and only the last `Rc` / `Arc` frees
// the value (#373). Appended wherever a drop of such an owner is
// stated; empty for any other owner. RustViz doesn't count references,
// so it can't say whether this is the last one.
/// Splits a `drop_note` for a sentence where "is dropped" isn't the end:
/// a holds note (" (including every String it holds)", #542) goes right
/// after "resource", before "is dropped"; an Rc note stays after it.
/// Returns (before "is dropped", after it).
pub fn split_drop_note(note: &str) -> (&str, &str) {
    if note.starts_with(" (including ") { (note, "") } else { ("", note) }
}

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

// `let b = Rc::clone(&a);` / `a.clone()` / `Rc::downgrade(&a)`: the new
// owner points to the same value; nothing is copied (#373).
pub fn event_dot_rc_call_acquire(my_name: &String, call: RcCall) -> String {
    let my_name_fmt = styled_name_html(my_name);
    match call {
        RcCall::Clone(k) if k.is_weak() => format!(
            "{0} is another Weak pointing to the same value (Weak::clone increases the weak count; nothing is copied)",
            my_name_fmt),
        RcCall::Clone(k) => format!(
            "{0} is another {1} to the same value ({1}::clone increases the reference count; nothing is copied)",
            my_name_fmt, k.strong_name()),
        RcCall::Downgrade(k) => format!(
            "{0} is a Weak pointing to the same value ({1}::downgrade increases the weak count; nothing is copied)",
            my_name_fmt, k.strong_name()),
    }
}

pub fn arrow_rc_call(fn_name: &String, to_name: &String, call: RcCall) -> String {
    let (fn_fmt, to_fmt) = (styled_name_html(fn_name), styled_name_html(to_name));
    match call {
        RcCall::Clone(k) if k.is_weak() => format!(
            "{0} makes another Weak pointing to the same value (nothing is copied), now owned by {1}",
            fn_fmt, to_fmt),
        RcCall::Clone(k) => format!(
            "{0} makes another {1} to the same value (nothing is copied), now owned by {2}",
            fn_fmt, k.strong_name(), to_fmt),
        RcCall::Downgrade(k) => format!(
            "{0} makes a Weak pointing to the same value ({1}'s strong count is unchanged; nothing is copied), now owned by {2}",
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

fn returned_value_containing(path: &[crate::facts::value_flow::ReturnPart], mut payload: String) -> String {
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
                format!("{} with {payload} in field {i}", ctor_value_phrase(variant)),
            ReturnPart::Field(ty, field) =>
                format!("{} with {payload} in field {}", ctor_value_phrase(ty), styled_name_html(field)),
        };
    }
    payload
}

pub(crate) fn returned_call_value(f: &crate::svg_generator::data::Function, path: &[crate::facts::value_flow::ReturnPart]) -> String {
    if f.result_try.is_some() {
        return callable_result_at("the caller", f, path, None);
    }
    let value = function_result_in_path(f, path);
    let returned = returned_value_containing(path, value);
    format!("The caller receives {returned}")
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

pub(crate) fn event_dot_try_into_returned_ctor(
    name: &str, kind: TryMove, path: &[crate::facts::value_flow::ReturnPart], value: bool,
) -> String {
    let (outcome, payload, early) = match kind {
        TryMove::Result => ("is `Ok`", "the value inside it", "is `Err`"),
        TryMove::Option => ("is `Some`", "the value inside it", "is `None`"),
        TryMove::Other => ("produces an output value", "that output", "produces a residual"),
    };
    let name = styled_name_html(name);
    let what = if value { "value" } else { "resource" };
    let returned = returned_value_containing(path, payload.into());
    format!("{name}'s {what} is moved into the `?`. If {name} {outcome}, the returned value can be {returned} if execution reaches that construction. If {name} {early}, the `?` returns early.")
}

pub(crate) fn copied_operator_reference(name: &str, operator: &str) -> String {
    let name = styled_name_html(name);
    let op = styled_name_html(operator);
    format!("Copy from {name} to {op}. The operator reads the value {name} points to through the copied reference")
}

pub(crate) fn copied_custom_try(binding: &str, input: &str) -> String {
    let binding = styled_name_html(binding);
    let input = styled_name_html(input);
    format!("The `?` takes a copy of {input}. If it produces an output value, {binding} is initialized with that output. Otherwise the `?` returns early.")
}

pub(crate) fn returned_borrow_of(place: &str, through: Option<&str>, string_data: bool, field: Option<&str>, raw: bool, mutable: bool) -> String {
    let reference = if mutable { "a mutable reference" } else { "a reference" };
    let target = if string_data {
        match (field, through) {
            (Some(field), Some(holder)) => format!("the string data in {}, reborrowed through {},",
                styled_name_html(field), styled_name_html(holder)),
            (Some(field), None) => format!("the string data in {}", styled_name_html(field)),
            (None, Some(holder)) => format!("the string data borrowed through {}", styled_name_html(holder)),
            (None, None) => "the data of a borrowed String".to_owned(),
        }
    } else {
        styled_name_html(place.strip_prefix("&mut ").or_else(|| place.strip_prefix('&')).unwrap_or(place))
    };
    let mut title = format!("{reference} to {target} is returned to the caller; the data it points to is not copied");
    if raw {
        title.push_str(". The pointee must stay valid for the lifetime of the returned reference");
    }
    title
}

// The other side of event_dot_move_into_try: `n` in `let n = r?;`.
// `holds`: "is initialized with the value", "acquires ownership of the
// resource", "is bound to the mutable reference", …
pub fn event_dot_acquire_from_try(my_name: &String, from: &String, kind: TryMove, holds: &str) -> String {
    let inside = match kind {
        TryMove::Result => format!("{}'s `Ok`", styled_name_html(from)),
        TryMove::Option => format!("{}'s `Some`", styled_name_html(from)),
        TryMove::Other => return format!(
            "{} {holds} produced by the `?` on {}", styled_name_html(my_name), styled_name_html(from)
        ),
    };
    format!("{} {holds} the `?` takes out of {inside}", styled_name_html(my_name))
}

// `x?` returns from the function on `Err` / `None`; every value the
// function still owns is dropped there (#430). The dot sits on the
// owner's column, which goes on: on success nothing happens here.
// `note`: what else the drop drops, or an Rc's count note (#542).
pub fn event_dot_owner_drop_if_try_returns(my_name: &String, note: &str) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let (holds, rest) = split_drop_note(note);
    format!(
        "If the `?` here returns early, {0}'s \
         resource{1} is dropped{2}. If the `?` succeeds, nothing happens to {0} here.",
        my_name_fmt, holds, rest
    )
}

// `p.f = f()?;` (#1151): p's own dot. If the `?` succeeds, the assignment
// gives the part `part` (drawn on its own column) a new value.
pub fn event_dot_owner_drop_if_try_returns_part(my_name: &String, note: &str, part: &str) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let (holds, rest) = split_drop_note(note);
    format!(
        "If the `?` here returns early, {0}'s \
         resource{1} is dropped{2}. If the `?` succeeds, the assignment to {3} runs.",
        my_name_fmt, holds, rest, styled_name_html(&part.to_string())
    )
}

// A dot that says more than the drop at a `?` (#1151): "If the `?`
// succeeds, nothing happens to s here" would contradict the dot's other
// lines (s is borrowed by `s.push_str(&f()?)`, moved by `(s, f()?)`).
// What is true either way is that the `?` itself doesn't drop it.
pub fn try_drop_with_other_events(drop_text: &str) -> Option<String> {
    let (head, owner) = drop_text.split_once(". If the `?` succeeds, nothing happens to ")?;
    let owner = owner.strip_suffix(" here.")?;
    Some(format!("{head}. If the `?` succeeds, {owner}'s resource isn't dropped here."))
}

// The same for a variable that holds a value on some paths only (moved,
// or given one, in some branches above, #1194): its drop flag decides
// whether the early return drops it.
pub fn event_dot_owner_drop_if_try_returns_maybe(my_name: &String, note: &str, only_assigned: bool, flag: bool) -> String {
    let name = styled_name_html(my_name);
    let (holds, rest) = split_drop_note(note);
    let condition = if only_assigned {
        "the branch that ran assigned it".to_owned()
    } else {
        format!("{name} still holds it")
    };
    let flag = if flag { " (Rust tracks this with a runtime drop flag)" } else { "" };
    format!(
        "If the `?` here returns early, {name}'s resource{holds} is dropped{rest} if {condition}{flag}. \
         If the `?` succeeds, nothing happens to {name} here.",
    )
}

fn staged_drop_payload(drop: &crate::facts::StagedDrop) -> String {
    match drop {
        crate::facts::StagedDrop::VariantPayload { variant, payload } => format!(
            ", including its {} field if the staged value was {}",
            styled_name_html(payload), styled_name_html(variant)
        ),
        _ => String::new(),
    }
}

pub fn event_dot_staged_drop_if_try_returns(my_name: &String, note: &str, drop: &crate::facts::StagedDrop) -> String {
    let name = styled_name_html(my_name);
    let noun = held(*drop != crate::facts::StagedDrop::Resource);
    let (holds, rest) = split_drop_note(note);
    let payload = staged_drop_payload(drop);
    let holds = if payload.is_empty() { holds } else { "" };
    format!(
        "If the `?` here returns early, it drops the {noun}{holds} moved from {name} into the temporary{rest}{payload}. \
         If the `?` succeeds, that {noun} isn't dropped by the `?`."
    )
}

pub fn vec_staged_drop_if_try_returns(drop: &crate::facts::StagedDrop) -> String {
    let noun = held(*drop != crate::facts::StagedDrop::Resource);
    let payload = staged_drop_payload(drop);
    format!(". If the `?` returns early, it drops the staged {noun}{payload}")
}

// The same for a struct some fields of which were moved out before the
// `?` (#1184): `scope_end` is what its scope end would say there
// (`event_dot_struct_partial_go_out_of_scope`), "p goes out of scope. p.a
// was moved out earlier, so only p.b is dropped."
pub fn event_dot_owner_drop_if_try_returns_partial(my_name: &String, scope_end: &str) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let rest = scope_end.strip_prefix(&format!("{} goes out of scope. ", my_name_fmt)).unwrap_or(scope_end);
    format!(
        "If the `?` here returns early, Rust drops \
         what is left of {0}: {1} If the `?` succeeds, nothing happens to {0} here.",
        my_name_fmt, rest
    )
}

// `let n = a? + b?;`: b's dot holds both a's `?` (b is dropped if it
// returns early) and b's own `?` (moves b). "If the `?` succeeds, nothing
// happens to b here" is about a's `?` only, but read next to the move it
// looks contradictory (#668). When the move is on the same dot, say which
// `?` each line is about, in evaluation order.
pub fn try_drop_before_own_try(drop_text: &str) -> Option<String> {
    let (lead, tail) = ("If the `?` here returns early", ". If the `?` succeeds, nothing happens to ");
    let rest = drop_text.strip_prefix(lead)?;
    let (head, owner) = rest.split_once(tail)?;
    let owner = owner.strip_suffix(" here.")?;
    Some(format!(
        "If an earlier `?` on this line returns early{head}. If it succeeds, {owner} is not dropped there; {owner}'s own `?` below moves it"
    ))
}

// `s = f()?;` (#1151): the `?` is part of the right-hand side, which runs
// before the assignment. If it returns early, the assignment never
// happens and s's current resource is dropped by the return; if it
// succeeds, the assignment gives s its new resource. The dot holds the
// drop text (event_dot_owner_drop_if_try_returns) and the reassignment's
// own text; this says the reassignment happens only on success, in place
// of "nothing happens to s here".
pub fn try_drop_then_reassign(drop_text: &str, reassign: &str) -> Option<String> {
    let (head, owner) = drop_text.split_once(". If the `?` succeeds, nothing happens to ")?;
    owner.strip_suffix(" here.")?;
    if !reassign.contains(" acquires ownership of a new resource")
        && !reassign.starts_with("The old value at ") {
        return None;
    }
    let reassign = reassign.strip_suffix('.').unwrap_or(reassign);
    // Mid-sentence, after the colon.
    let reassign = match reassign.strip_prefix("The old value at ") {
        Some(rest) => format!("the old value at {rest}"),
        None => reassign.to_owned(),
    };
    Some(format!("{head}. If the `?` succeeds, the assignment runs: {reassign}."))
}

// `return if b { p } else { q };` in a branch (#697): the value the
// `return` hands to the caller is one of the `if`'s branch values; `p`
// is the one that isn't it on the paths through the others, where it is
// dropped as the function returns. The dot sits on p's column.
// `value`: p holds a value with nothing to drop. `note`: see
// event_dot_owner_drop_if_try_returns.
pub fn event_dot_owner_drop_unless_returned(my_name: &String, value: bool, note: &str, is_break: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    if is_break {
        let (holds, rest) = split_drop_note(note);
        let other = if value { format!("{my_name_fmt} goes out of scope with nothing to drop") }
            else { format!("{my_name_fmt}'s resource{holds} is dropped here{rest}") };
        return format!("If the break selects {my_name_fmt}, its value moves out with the break. If it selects another value, {other}.");
    }
    if value {
        return format!(
            "The `return` here hands the caller one of the values its `if` / `match` chooses between. \
             If that value isn't {0}'s, {0} goes out of scope here as the function returns (it has \
             nothing to drop). If it is {0}'s, {0}'s value goes to the caller.",
            my_name_fmt
        );
    }
    let (holds, rest) = split_drop_note(note);
    format!(
        "The `return` here hands the caller one of the values its `if` / `match` chooses between. \
         If that value isn't {0}'s, {0}'s resource{1} is dropped here as the function returns{2}. \
         If it is {0}'s, its resource goes to the caller instead and isn't dropped.",
        my_name_fmt, holds, rest
    )
}

// A variable moved (or copied) into the temporary that a tuple / struct
// / array literal on the right of a `let` builds, where the pattern
// doesn't bind it by value (`_`, `..`, a `ref` binding): #439. The
// temporary is dropped at the end of the statement, unless a `ref`
// binding borrows from it, which extends it to the end of the block.
pub fn event_dot_literal_temporary_acquire(from_name: &String, ends_with_statement: bool, assign: bool) -> String {
    if assign {
        return format!(
            "The temporary that the literal on the right of this destructuring assignment builds takes the value of {0}. Rust drops it, with that value, as soon as the assignment has taken it apart, before the places on the left get their new values",
            styled_name_html(from_name)
        );
    }
    let when = if ends_with_statement {
        "No `ref` binding borrows from it, so Rust drops it at the end of this statement"
    } else {
        "A `ref` binding borrows from it, so it lives until the end of the enclosing block, not just to the end of the statement"
    };
    format!(
        "The temporary that the literal on the right of this let builds takes the value of {0}. {1}",
        styled_name_html(from_name), when
    )
}

// The same for a call's result in that literal (`mk()` in `let (a, _) =
// (1, mk());`, #1376), which the pattern doesn't bind by value; `assign`:
// the literal of a destructuring assignment (`(a, _) = (1, mk());`, #1387).
pub fn event_dot_literal_temporary_takes_result(from_name: &String, ends_with_statement: bool, assign: bool) -> String {
    if assign {
        return format!(
            "The temporary that the literal on the right of this destructuring assignment builds takes the value that {0}. Rust drops it, with whatever the pattern doesn't assign to a place, as soon as the assignment has taken it apart, before the places on the left get their new values",
            temporary_source(from_name)
        );
    }
    let when = if ends_with_statement {
        "No `ref` binding borrows from it, so Rust drops it at the end of this statement, with whatever the pattern didn't bind by value"
    } else {
        "A `ref` binding borrows from it, so it lives until the end of the enclosing block, not just to the end of the statement"
    };
    format!(
        "The temporary that the literal on the right of this let builds takes the value that {0}. {1}",
        temporary_source(from_name), when
    )
}

// The start of the temporary of a literal on the right of a `let`, when
// no variable is moved into it (every element the pattern leaves is a
// fresh value, #483). Dropped at the end of the statement: with a `ref`
// binding it is the extended kind, whose start says why it lives on.
pub fn event_dot_literal_temporary_start(assign: bool) -> String {
    if assign {
        // `(x, _) = (m(), n());` (#1387).
        return "The literal on the right of this destructuring assignment builds a temporary. Rust drops it, with whatever the pattern doesn't assign to a place, as soon as the assignment has taken it apart, before the places on the left get their new values".to_owned();
    }
    "The literal on the right of this let builds a temporary. No `ref` binding borrows from it, so Rust drops it at the end of this statement, with whatever the pattern didn't bind by value".to_owned()
}

//     0
//     
// f1  *   the star event
// example: 
// fn calculate_length(s: &String) -> usize { // here s is initialized to some value
//    /* something happens */
// }
pub fn event_dot_init_param(my_name: &String) -> String {
    // update styling
    let my_name_fmt = styled_name_html(my_name);
    
    format!(
        "{0} is initialized as the function argument",
        my_name_fmt
    )
}


/* The Event dot is the source of an arrow, we typically follow the following format: 
   ... to <Resource Owner 1>
 */

// A pattern copies a value inside my_name out (`if let Some(x) = opt`,
// `Fruit::Apple(z) =>` on `match x`): not all of my_name, which need
// not even be Copy (#866).
pub fn event_dot_copy_inside_to(my_name: &String) -> String {
    format!("a value inside {0} is copied", styled_name_html(my_name))
}

// A `&` sub-pattern copies the value a reference stored inside my_name
// points to (`if let Some(&x) = orr`): not my_name's value, nor a value
// inside it (#874). `part`: only a value inside that one (`Some(&(a,
// b))`).
pub fn event_dot_copy_pointee_to(my_name: &String, part: bool) -> String {
    if part {
        format!("a value inside the value a reference inside {0} points to is copied", styled_name_html(my_name))
    } else {
        format!("the value a reference inside {0} points to is copied", styled_name_html(my_name))
    }
}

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

// 1   0
//     |
// o<--*   the star event
// |
pub fn event_dot_move_to(my_name: &String, holds_value: bool) -> String {
    format!("{0}'s {1} is moved", styled_name_html(my_name), held(holds_value))
}

// `p = Pair { a: .., b: p.b };` / `t = (s, t.1);` (#1411): the
// right-hand side runs first and moves p.b into the new value, which
// the assignment then puts into p, so p.b holds the same resource again.
pub fn event_dot_move_out_for_new_value(my_name: &String, holds_value: bool) -> String {
    format!("{0}'s {1} is moved into the new value the right-hand side builds (it runs before the assignment)",
        styled_name_html(my_name), held(holds_value))
}

pub fn event_dot_back_with_new_value(my_name: &String, holds_value: bool) -> String {
    format!("{0} gets the same {1} back, as part of the new value assigned here",
        styled_name_html(my_name), held(holds_value))
}

// `let [_, b] = arr;` after `let [a, _] = arr;` (#1302): the move of the
// last element(s) still in the array; nothing is left in it.
pub fn event_dot_move_last_elems(place: &String, arr: &String, holds_value: bool) -> String {
    format!("{0}'s {1} is moved; nothing is left in {2}", styled_name_html(place), held(holds_value), styled_name_html(arr))
}

// Source dot for the head of a `for` loop that is moved into the
// iterator `IntoIterator::into_iter` builds from it (`for s in v`, `v:
// Vec<String>`), when that iterator has drop glue (#482). Its drop is
// stated where the loop ends, on the iterator's `(temporary N)` column
// (#469).
pub fn event_dot_move_into_loop_iterator(my_name: &String) -> String {
    format!(
        "{0}'s resource is moved into the `for` loop's iterator",
        styled_name_html(my_name)
    )
}

// Source dot for a `for` loop's head that is an iterator already (`for
// s in it`, `it: vec::IntoIter<String>`): `into_iter` hands it back
// unchanged, so it becomes the loop's iterator, and the loop drops it
// (`event_dot_loop_iterator_drop`) (#482).
pub fn event_dot_move_iterator_into_loop(my_name: &String) -> String {
    format!(
        "{0}'s resource is moved into the `for` loop, which uses it as its iterator",
        styled_name_html(my_name)
    )
}

// The drop of the iterator a `for` loop took from a variable (`for s in
// it`), on that variable's column: where the loop ends (also when a
// `break` leaves it), or at a `return` from inside the loop (`early`)
// (#482). What the iterator still owns goes with it: the elements it
// hasn't handed out, a `vec::IntoIter`'s buffer.
pub fn event_dot_loop_iterator_drop(my_name: &String, left: LoopLeft, early: &[usize]) -> String {
    match left {
        LoopLeft::Return => format!(
            "{0}'s former resource, the `for` loop's iterator, is dropped here: the function returns from inside the loop. Whatever the iterator still owns is dropped with it (such as elements it hasn't handed out yet)",
            styled_name_html(my_name)
        ),
        LoopLeft::Break => format!(
            "{0}'s former resource, the `for` loop's iterator, is dropped here: this `break` leaves the `for` loop. Whatever the iterator still owns is dropped with it (such as elements it hasn't handed out yet)",
            styled_name_html(my_name)
        ),
        LoopLeft::Try => format!(
            "If the `?` here returns early, {0}'s former resource, the loop's iterator, is dropped, along with whatever it still owns (such as elements it hasn't handed out yet). If the `?` succeeds, nothing happens to the iterator here.",
            styled_name_html(my_name)
        ),
        LoopLeft::Panic => format!(
            "{0}'s former resource, the `for` loop's iterator, is dropped here, as the panic unwinds out of the loop. Whatever the iterator still owns is dropped with it (such as elements it hasn't handed out yet)",
            styled_name_html(my_name)
        ),
        LoopLeft::Continue => format!(
            "{0}'s former resource, the `for` loop's iterator, is dropped here: this `continue` leaves the `for` loop and goes on to the next iteration of the outer loop. Whatever the iterator still owns is dropped with it (such as elements it hasn't handed out yet)",
            styled_name_html(my_name)
        ),
        LoopLeft::End => format!(
            "{0}'s former resource, the `for` loop's iterator, is dropped when the `for` loop ends{1}, along with whatever it still owns (such as elements it hasn't handed out yet)",
            styled_name_html(my_name), or_at_returns(early)
        ),
    }
}

// Source dot for a by-value capture of a closure literal passed to a
// call (`thread::spawn(move || ..v..)`). The resource goes into the
// closure, and is dropped when the closure is, not when the call returns.
pub fn event_dot_move_into_closure_arg(my_name: &String, callee: &String, value: bool) -> String {
    if value {
        return format!(
            "{0}'s value is moved into a closure passed to {1}",
            styled_name_html(my_name),
            styled_name_html(callee)
        );
    }
    format!(
        "{0}'s resource is moved into a closure passed to {1}; it's dropped when that closure is dropped",
        styled_name_html(my_name),
        styled_name_html(callee)
    )
}

// Source dot for a by-value capture of a closure literal that the fn
// returns (`move |x| s.len() + x` as the tail): the closure goes to the
// caller carrying the captured value, so the value isn't dropped here.
pub fn event_dot_move_into_returned_closure(my_name: &String, value: bool) -> String {
    format!(
        "{0}'s {1} is moved into the returned closure, which goes to the caller",
        styled_name_html(my_name),
        held(value)
    )
}

pub fn event_dot_copy_into_returned_closure(my_name: &String) -> String {
    format!(
        "{0}'s value is copied into the returned closure",
        styled_name_html(my_name)
    )
}

pub fn event_dot_copy_into_closure_arg(my_name: &String, callee: &String) -> String {
    format!(
        "{0}'s value is copied into a closure passed to {1}",
        styled_name_html(my_name),
        styled_name_html(callee)
    )
}

// `drop(s);`: the value is moved into `std::mem::drop`, which drops it.
pub fn event_dot_move_to_drop(my_name: &String, fn_name: &String, value: bool, note: &str) -> String {
    format!(
        "{0}'s {2} is moved into {1}, which drops it{3}",
        styled_name_html(my_name),
        styled_name_html(fn_name),
        held(value),
        note
    )
}

// `let (ref a, ..) = (s, t);`: s is moved into the tuple temporary,
// which has no column. That temporary is dropped at the end of the
// statement, or, when a `ref` binding borrows from it, at the end of
// the block; this tooltip is where that drop is stated.
pub fn event_dot_move_to_temporary(my_name: &String, extended: bool) -> String {
    format!(
        "{0}'s resource is moved into a temporary that is dropped at the end of {1}",
        styled_name_html(my_name),
        if extended { "the block (a `ref` binding borrows from it)" } else { "this statement" }
    )
}

// `let _ = (p, 5);` with `p: P { a: i32 }` (#1301): p is moved into the
// tuple, which has nothing to drop and is discarded at the end of the
// statement.
pub fn event_dot_move_value_to_temporary(my_name: &String) -> String {
    format!(
        "{0}'s value is moved into a temporary that is discarded at the end of this statement (it has nothing to drop)",
        styled_name_html(my_name)
    )
}

// `match Some(c) { Some(_) => .., None => .. }`, `if let Some(_) = Some(c)`:
// c is moved into the temporary the `match` / `if let` examines, and no
// arm binds it by value, so it is dropped with the temporary, when the
// scrutinee's scope ends (`when`, e.g. "when the `match` ends").
pub fn event_dot_move_to_scrutinee_temporary(my_name: &String, what: &str, when: &str) -> String {
    format!(
        "{0}'s resource is moved into a temporary that this {1} examines; the temporary is dropped {2}",
        styled_name_html(my_name),
        what,
        when
    )
}

// "the temporary tuple (p, q)", or just "the temporary tuple" when the
// scrutinee is too long to quote. A constructor scrutinee taken apart
// the same way (`match Some(f)`, #807) builds "the temporary value
// Some(f)" (its text never starts with a parenthesis).
fn temporary_tuple(tuple: &String) -> String {
    if tuple.is_empty() {
        "the temporary tuple".to_owned()
    } else if !is_tuple_text(tuple) {
        format!("the temporary value {}", styled_name_html(tuple))
    } else {
        format!("the temporary tuple {}", styled_name_html(tuple))
    }
}

// Whether a scrutinee temporary's text (see `temporary_tuple`) is a
// tuple's, rather than a constructor's.
fn is_tuple_text(tuple: &str) -> bool {
    tuple.is_empty() || tuple.starts_with('(')
}

// "tuple", or "temporary" for a constructor's value (#807).
fn tuple_noun(tuple: &str) -> &'static str {
    if is_tuple_text(tuple) { "tuple" } else { "temporary" }
}

// `if let (Some(_), Some(r)) = (p, q)` / `match (x, y)`: building the
// tuple moves p into it (#327). Where the tuple is dropped, a
// TupleTempDrop dot says so (event_dot_tuple_temp_drop).
pub fn event_dot_move_to_tuple_temporary(my_name: &String, tuple: &String, value: bool) -> String {
    format!("{0}'s {1} is moved into {2}", styled_name_html(my_name), held(value), temporary_tuple(tuple))
}

// The scrutinee tuple is dropped, and with it whatever of each
// variable's value the pattern didn't move out (#327). Timing is for
// edition 2024 (what RustViz compiles with): an `if let` drops its
// scrutinee's temporaries at the end of the if branch, or before the
// else branch when the pattern doesn't match; a `match` keeps them to
// the end of its statement.
pub fn event_dot_tuple_temp_drop(tuple: &String, at: TupleDropAt, with: &[TupleLeft]) -> String {
    let noun = tuple_noun(tuple);
    let tuple = temporary_tuple(tuple);
    let (lead, when) = match at {
        // Worded like event_dot_owner_drop_if_try_returns (#653).
        TupleDropAt::TryReturns => ("If the `?` here returns early, ", ""),
        TupleDropAt::IfEnd => ("", "here, at the end of the if branch"),
        TupleDropAt::IfExit => ("", "when the if branch leaves early"),
        TupleDropAt::Else => ("The pattern didn't match, so ", "here, before the else branch runs"),
        TupleDropAt::NoElse => ("The pattern didn't match, so ", "here"),
        TupleDropAt::MatchArm => ("", "after this arm, when the match ends"),
        TupleDropAt::MatchArmStmt => ("", "after this arm, at the end of the statement the match is in"),
        TupleDropAt::MatchArmExit => ("", "when this arm leaves the match early"),
        TupleDropAt::MatchHere => ("", "here, at the end of the match"),
    };
    let tuple = if lead.is_empty() {
        let mut c = tuple.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    } else {
        tuple
    };
    // "p's resource", "p's and q's resources", "the rest of x's
    // resource and y's resource". An or-pattern arm whose alternatives
    // take from different variables (`(Some(x), _) | (_, Some(x))`,
    // #533): what's left of them depends on which alternative matched,
    // so "whatever of a's and b's resources x didn't take", listed
    // after the others ("c's resource and whatever of …").
    let (plain, taken): (Vec<&TupleLeft>, Vec<&TupleLeft>) = with.iter().partition(|w| w.takers.is_empty());
    let mut parts: Vec<String> = if plain.len() > 1 && plain.iter().all(|w| !w.rest && w.rc.is_none()) {
        let names: Vec<String> = plain.iter().map(|w| format!("{}'s", styled_name_html(&w.name))).collect();
        vec![format!("{} resources", join_and(&names))]
    } else {
        plain.iter().map(|w| format!(
            "{}{}'s resource{}",
            if w.rest { "the rest of " } else { "" },
            styled_name_html(&w.name),
            rc_drop_note(w.rc),
        )).collect()
    };
    let mut groups: Vec<(&Vec<String>, Vec<&TupleLeft>)> = Vec::new();
    for w in taken {
        // (An Rc's note goes on its own item.)
        match groups.iter_mut().find(|(t, ws)| **t == w.takers && w.rc.is_none() && ws.iter().all(|o| o.rc.is_none())) {
            Some((_, ws)) => ws.push(w),
            None => groups.push((&w.takers, vec![w])),
        }
    }
    for (takers, ws) in groups {
        let names: Vec<String> = ws.iter().map(|w| format!("{}'s", styled_name_html(&w.name))).collect();
        let notes: String = ws.iter().map(|w| rc_drop_note(w.rc)).collect();
        let takers: Vec<String> = takers.iter().map(|n| styled_name_html(n)).collect();
        parts.push(format!("whatever of {} resource{}{} {} didn't take",
            join_and(&names), if ws.len() > 1 { "s" } else { "" }, notes, join_and(&takers)));
    }
    let items = join_and(&parts);
    if at == TupleDropAt::TryReturns {
        return format!("{lead}{tuple} is dropped, and with it {items}. If the `?` succeeds, nothing happens to the {noun} here.");
    }
    format!("{lead}{tuple} is dropped {when}, and with it {items}")
}

// def fn(p):
//  p
//  |
//  *-->   the return event
//
pub fn event_dot_move_to_caller(my_name: &String, holds_value: bool) -> String {
    format!("{0}'s {1} is moved to the caller", styled_name_html(my_name), held(holds_value))
}

/// `let n = *slots[0];`: `place` is `*slots[0]`; the value copied is
/// the one the reference stored in `slots[0]` points to, not slots's own.
/// What is copied is Copy, so a value, never a resource (#1163).
pub fn event_dot_copy_through_element(place: &String) -> String {
    let elem = place.strip_prefix('*').unwrap_or(place).trim_start();
    format!("the value {0} points to is copied", styled_name_html(&elem.to_owned()))
}

pub fn event_dot_move_through_element(place: &String, holds_value: bool) -> String {
    let elem = place.strip_prefix('*').unwrap_or(place).trim_start();
    format!("the {1} {0} points to is moved", styled_name_html(&elem.to_owned()), held(holds_value))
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

/// fx9: a Copy value (or a `&T`, `pointee_copy` says whether what it points
/// to is a value) copied into an aggregate the call's operand is built from
/// (`push((r, &c))`): the aggregate has no column of its own, so the source's
/// dot says where the copy goes. The aggregate may itself sit inside the value
/// the call receives (`extend([(r, &mut b)])`), so only "part of" is claimed.
pub fn event_dot_copy_into_aggregate(my_name: &String, reference: Option<bool>, aggregate: Option<&str>, callee: &str) -> String {
    let (name, callee) = (styled_name_html(my_name), styled_name_html(&callee.to_owned()));
    // (The aggregate as written when the model knows it; else only that the
    // copy ends up in what the call receives.)
    let into = match aggregate {
        Some(a) => format!("copied into {a}, part of what is passed to {callee}"),
        None => format!("copied; the copy is part of what is passed to {callee}"),
    };
    match reference {
        Some(pointee_copy) => format!("{name}'s reference is {into} (not the {0} it points to)", held(pointee_copy)),
        None => format!("{name}'s value is {into}"),
    }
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

pub fn event_dot_ref_copied(my_name: &String, pointee_copy: bool) -> String {
    format!(
        "{0}'s reference is copied (not the {1} it points to)",
        styled_name_html(my_name),
        held(pointee_copy)
    )
}

// 1   0
//     |
// o<--*   the star event (&)
// |   |
//
// Source-side dot at the start of an immutable borrow. Names the
// borrower so the tooltip ties back to the column the data is
// flowing into. `&T` doesn't exclude further `&T`s but does prevent
// mutating or moving X while the loan is live. The restriction is
// phrased as "while the borrow is live" rather than "until Y's last
// use": the loan can outlive Y (`let z = y;` copies/moves it on, and
// for a function Y a returned reference can carry it past the call).
//
// The clause is omitted (`omit_read_only`) when X is itself a shared
// reference (`&*r`, `&r`, `show(r)` with r: `&T`): X was already
// read-only, so the borrow adds no restriction worth teaching. It is
// also omitted when X has interior mutability (`c.borrow_mut()` on a
// `RefCell`, `cell.set(..)`, `m.lock()`): those methods take `&self`
// and mutate X through the shared borrow, so "read-only" would be
// false.
// `holds_value`: X is a Copy-typed owner, so its "value" is borrowed (#274).
/// A borrower's name as a clause says it: a place or call in code font,
/// the `for` loop's iterator as words (D22).
fn borrower_html(name: &str) -> String {
    if name == LOOP_ITERATOR_HOLDER { name.to_owned() } else { styled_name_html(name) }
}

pub fn event_dot_static_lend(my_name: &String, target_name: &String, omit_read_only: bool, holds_value: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let target_name_fmt = borrower_html(target_name);
    if omit_read_only {
        format!(
            "{0}'s {2} is immutably borrowed by {1}",
            my_name_fmt, target_name_fmt, held(holds_value)
        )
    } else {
        format!(
            "{0}'s {2} is immutably borrowed by {1}; {0} is read-only while the borrow is live",
            my_name_fmt, target_name_fmt, held(holds_value)
        )
    }
}

// 1   0
//     |
// o<--*   the star event (&mut)
// |
//
/// The new renderer supplies the borrowed MIR place's kind and exact type.
/// A reference's binding slot and its referent have different restrictions.
pub(crate) fn event_dot_lend_typed(
    name: &str, dest: &str, kind: crate::facts::semantics::LoanKind,
    target: crate::facts::semantics::BorrowTarget,
    value_type: Option<crate::facts::semantics::ValueType>, staged: bool,
) -> String {
    use crate::facts::semantics::{BorrowTarget, LoanKind};
    let n = styled_name_html(name);
    let d = styled_name_html(dest);
    let how = match kind { LoanKind::Shared => "immutably", LoanKind::Mutable => "mutably",
        LoanKind::Unique => "uniquely (exclusively)", LoanKind::Reserved => "reserved for a mutable borrow", LoanKind::Unknown => "currently" };
    let by = if staged { format!("this branch's value, which is stored in {d} after the branches join") } else { d };
    let noun = if value_type.is_some_and(|t| t.resource) { "resource" } else { "value" };
    let what = match target {
        BorrowTarget::BindingSlot => format!("The reference stored in {n}"),
        BorrowTarget::Referent => format!("The {noun} behind {n}"),
        BorrowTarget::Projected => format!("A projected place of {n}"),
        BorrowTarget::Value => format!("{n}'s {noun}"),
        BorrowTarget::Unknown => n.clone(),
    };
    let restriction = if kind == LoanKind::Unknown {
        "the borrow checker restricts conflicting access while this loan is live".to_owned()
    } else if kind == LoanKind::Reserved {
        "shared reads are allowed until the call starts, but conflicting writes and moves are restricted".to_owned()
    } else { match (target, kind.exclusive()) {
        (BorrowTarget::BindingSlot, false) => format!("{n} cannot be replaced while the borrow is live"),
        (BorrowTarget::BindingSlot, true) => format!("{n} cannot be used or replaced while the borrow is live"),
        (BorrowTarget::Referent, true) => format!("the original reference held in {n} can't be used to access that data while the borrow is live"),
        (BorrowTarget::Referent, false) => format!("the borrowed data can only be read through {n} while the borrow is live"),
        (BorrowTarget::Projected, true) => "the borrowed place cannot be used while the borrow is live".to_owned(),
        (BorrowTarget::Projected, false) => "the borrowed place is read-only while the borrow is live".to_owned(),
        (BorrowTarget::Unknown, _) => "the borrow checker restricts conflicting access while this loan is live".to_owned(),
        (_, true) => format!("{n} can't be used while the borrow is live"),
        (_, false) => format!("{n} is read-only while the borrow is live"),
    }};
    let action = if kind == LoanKind::Reserved { how.to_owned() } else { format!("{how} borrowed") };
    format!("{what} is {action} by {by}; {restriction}")
}

/// tr3: a part with no column of its own lent where its column's dot is
/// drawn: `p.a` reached through the reference `p` ("p.a is mutably
/// borrowed by push_str through p"), or a part of an owner's value
/// (`b.name` inside a Box). A shared loan says nothing about writes: the
/// part may have interior mutability (`Cell`). `by` is already styled.
pub(crate) fn event_dot_lend_unseen_part(part: &str, column: &str, by: &str, kind: crate::facts::semantics::LoanKind, through_ref: bool, kept: &[String]) -> String {
    use crate::facts::semantics::LoanKind;
    let p = styled_name_html(part);
    let c = styled_name_html(column);
    let how = match kind { LoanKind::Shared => "immutably", LoanKind::Mutable => "mutably",
        LoanKind::Unique => "uniquely (exclusively)", LoanKind::Reserved => "reserved for a mutable borrow", LoanKind::Unknown => "currently" };
    let action = if kind == LoanKind::Reserved { how.to_owned() } else { format!("{how} borrowed") };
    let whose = if through_ref { format!(" through {c}") } else { format!(" (part of {c}'s value)") };
    let restriction = if kind.exclusive() { format!("; {p} can't be used while the borrow is live") } else { String::new() };
    // (`kept`: who keeps the loan after the call, already styled.)
    let then = if kept.is_empty() { String::new() } else { format!(", then kept borrowed by {}", kept.join(" or ")) };
    format!("{p} is {action} by {by}{whose}{then}{restriction}")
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

/// S2: who gets a staged value where its `let` finishes, said after the
/// value (`when`): the binding (`dest`), or, with a destructuring pattern,
/// the bindings it takes the value apart into (each gets its part).
pub(crate) fn staged_binding_when(dest: &str, pattern: Option<&[String]>, init: crate::facts::draw_model::LetInit) -> String {
    use crate::facts::draw_model::LetInit;
    let d = styled_name_html(dest);
    let Some(names) = pattern else {
        return match init {
            LetInit::Branch => format!("it is stored in {d} after the branches join"),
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

/// S2: a value MIR stores in a `let` binding's slot before the binding
/// exists (E0425 inside its own initializer): the branch's, block's or
/// loop's value, which the binding gets where its `let` finishes (a mark
/// of its own there: G6, no later row named here).
/// `what` says what the value is ("owns a resource").
pub(crate) fn staged_binding_value(dest: &str, pattern: Option<&[String]>, what: Option<&str>, init: crate::facts::draw_model::LetInit) -> String {
    use crate::facts::draw_model::LetInit;
    let value = match init {
        LetInit::Branch => "This branch's value",
        LetInit::Block => "The block's value",
        LetInit::Loop => "The loop's value",
        LetInit::Expr => "The initializer's value",
    };
    let when = staged_binding_when(dest, pattern, init);
    match what {
        Some(what) => format!("{value} {what}; {when}"),
        None => format!("{value} is computed here; {when}"),
    }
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
        LetInit::Branch => format!("{d} gets this branch's value after the branches join"),
        LetInit::Block => format!("{d} gets the block's value when the block ends"),
        LetInit::Loop => format!("{d} gets the loop's value when the loop ends"),
        LetInit::Expr => format!("{d} gets the initializer's value when it finishes"),
    }
}

/// S2: a source moved into an initializer's value (`what`: "t's resource is
/// moved into"), which `dest` gets where its `let` finishes.
pub(crate) fn staged_binding_move(what: &str, dest: &str, pattern: Option<&[String]>, init: crate::facts::draw_model::LetInit) -> String {
    use crate::facts::draw_model::LetInit;
    let value = match init {
        LetInit::Branch if pattern.is_none() => return format!("{what} this branch's value, which is stored in {} after the branches join", styled_name_html(dest)),
        LetInit::Branch => "this branch's value",
        LetInit::Block => "the block's value",
        LetInit::Loop => "the loop's value",
        LetInit::Expr => "the initializer's value",
    };
    format!("{what} {value}; {}", staged_binding_when(dest, pattern, init))
}

// D1: the arm's dot on the destination's lane, where the arm's value takes
// a loan of a lender (its place as MIR borrows it, `a`, `*r`). Arms on one
// row share the dot: the selected arm's value borrows one of theirs.
pub fn event_dot_branch_value_borrows(dest: &String, lenders: &[String], mutable: bool) -> String {
    let how = if mutable { "mutably" } else { "immutably" };
    let names: Vec<String> = lenders.iter().map(|l| styled_name_html(l)).collect();
    match names.as_slice() {
        [one] => format!("This branch's value {how} borrows {one}; it is stored in {} after the branches join.", styled_name_html(dest)),
        _ => format!("The selected branch's value {how} borrows {}; it is stored in {} after the branches join.", names.join(" or "), styled_name_html(dest)),
    }
}

// Source-side dot at the start of a mutable borrow. The freeze
// note is the pedagogical payload — `&mut T` is exclusive, so X
// is unusable (not just read-only) while the loan is live. Same
// "while the borrow is live" phrasing as `event_dot_static_lend`,
// for the same reason, so a reader can spot the read-only-vs-unusable
// distinction by hovering both kinds.
pub fn event_dot_mut_lend(my_name: &String, target_name: &String, holds_value: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let target_name_fmt = borrower_html(target_name);
    format!(
        "{0}'s {2} is mutably borrowed by {1}; {0} can't be used while the borrow is live",
        my_name_fmt, target_name_fmt, held(holds_value)
    )
}

fn mutable_receiver_call(f: &Function) -> String {
    let callee = styled_name_html(&f.name);
    if f.receiver_has_empty_args { format!("the call {callee}()") } else { format!("the call to {callee}") }
}

pub(crate) fn event_dot_mutable_callable_lend(name: &str, f: &Function, holds_value: bool) -> String {
    let name = styled_name_html(name);
    let call = mutable_receiver_call(f);
    format!("{name}'s {} is mutably borrowed for {call}. {name} can't be used while the borrow is live", held(holds_value))
}

// Lender dot when the lender r is itself a reference (#313): `let r2 =
// &mut *r;`, `let r3 = &*r;`, `r.push('a')`, `add(r)`. r owns nothing,
// so what's borrowed is what r points to (r's own lender's data),
// reached through r. While a mutable borrow through r is live r can't
// be used; during a shared one a `&mut` r is read-only. A `&T` r can't
// hand out mutable access to its referent, so a mutable borrow from it
// (`&mut r` on a `let mut r: &T`) borrows the reference r itself.
// `pointee_copy`: r points to a Copy type, so it's a "value" (#312).
pub fn event_dot_lend_through_ref(ref_name: &String, target_name: &String, mutable: bool, ref_is_mut: bool, pointee_copy: bool) -> String {
    let r = styled_name_html(ref_name);
    let t = styled_name_html(target_name);
    let noun = held(pointee_copy);
    match (mutable, ref_is_mut) {
        (true, true) => format!(
            "the {2} {0} points to is mutably borrowed by {1} through {0}; {0} can't be used while the borrow is live",
            r, t, noun),
        (true, false) => event_dot_mut_lend_ref_var(ref_name, target_name),
        (false, true) => format!(
            "the {2} {0} points to is immutably borrowed by {1} through {0}",
            r, t, noun),
        (false, false) => format!(
            "the {2} {0} points to is immutably borrowed by {1}",
            r, t, noun),
    }
}

// Lender dot of a reborrow through r that r itself receives (`r = &mut
// *r;`, `r = r;`, #1123, #1556): the loan is of what r points to, and its
// holder is r, so r isn't kept from use; it is used through the new
// reference.
pub fn event_dot_self_reborrow_lend(ref_name: &String, mutable: bool, pointee_copy: bool) -> String {
    let r = styled_name_html(ref_name);
    let how = if mutable { "mutably" } else { "immutably" };
    format!("the {} {r} points to is {how} borrowed again through {r}, and {r} itself holds the new reference; {r} is used through it", held(pointee_copy))
}

// Lender dot of `&mut r` with r a reference variable: r itself is
// borrowed (the borrower is a `&mut &mut T` / `&mut &T`), not what it
// points to. Always so for a `&T` r, which can't hand out mutable
// access to its referent; for a `&mut T` r only when written `&mut r`,
// not `&mut *r` (#914).
pub fn event_dot_mut_lend_ref_var(ref_name: &String, target_name: &String) -> String {
    format!(
        "{0} is mutably borrowed by {1}; {0} can't be used while the borrow is live",
        styled_name_html(ref_name), styled_name_html(target_name))
}

// Where the borrow of event_dot_mut_lend_ref_var ends.
pub fn event_dot_mut_reacquire_ref_var(ref_name: &String) -> String {
    format!("{0} is no longer mutably borrowed", styled_name_html(ref_name))
}

// Lender dot of `&r` with r a reference variable: r itself is borrowed
// (the borrower is a `&&T` / `&&mut T`), not what it points to (that's
// `&*r`), so r can't be reassigned, nor a `&mut T` r written through,
// while the borrow is live (#925). The shared counterpart of
// event_dot_mut_lend_ref_var, worded like event_dot_static_lend.
pub fn event_dot_static_lend_ref_var(ref_name: &String, target_name: &String) -> String {
    format!(
        "{0} is immutably borrowed by {1}; {0} is read-only while the borrow is live",
        styled_name_html(ref_name), styled_name_html(target_name))
}

// Where the borrow of event_dot_static_lend_ref_var ends.
pub fn event_dot_static_reacquire_ref_var(ref_name: &String) -> String {
    format!("{0} is no longer immutably borrowed", styled_name_html(ref_name))
}

// Lender dot where a borrow through the reference r ends (#313); the
// counterpart of event_dot_lend_through_ref. `borrower` is the
// reference / function / closure whose borrow ended, when known.
// "the resource r points to is no longer borrowed" alone would be
// false: r's own borrow of it is still live. No "r can be used
// again": a call can consume r instead (`take(r)` with a generic
// parameter moves it; #200), and the borrow can live on in the call's
// result (`let w = first(r);`).
pub fn event_dot_reacquire_through_ref(ref_name: &String, borrower: Option<&String>, mutable: bool, ref_is_mut: bool, pointee_copy: bool) -> String {
    let r = styled_name_html(ref_name);
    let noun = held(pointee_copy);
    if mutable && !ref_is_mut {
        return event_dot_mut_reacquire_ref_var(ref_name);
    }
    match borrower {
        Some(b) => format!("{1} no longer borrows the {2} {0} points to", r, styled_name_html(b), noun),
        None => format!("the {1} {0} points to is no longer borrowed through {0}", r, noun),
    }
}

// Lender dot of a method call whose receiver r is a reference to a
// reference (`r.len()` with `r: &&String`, `r.push('!')` with `r: &mut
// &mut String`): the call borrows what `*r` points to (`**r`), not the
// reference `*r` that r points to (#952). `derefs`: how many `*` name
// the reference that points to the borrowed place (1 for `**r`).
// Otherwise as event_dot_lend_through_ref.
// `pointer`: the reference pointing to what's borrowed (`*r`, `*k`, or
// an array element `k[0]`, #1319); `via`: what the call borrows through
// (r, k, k[0]); `ref_name`: the column's variable, which can't be used
// meanwhile (for `k[0]`, rustc's borrow checker counts any use of k's
// elements as a conflict).
pub fn event_dot_lend_deep(ref_name: &String, pointer: &str, via: &str, target_name: &String, mutable: bool, ref_is_mut: bool, holds_value: bool) -> String {
    let r = styled_name_html(ref_name);
    let place = styled_name_html(pointer);
    let via = styled_name_html(via);
    let t = styled_name_html(target_name);
    let noun = held(holds_value);
    match (mutable, ref_is_mut) {
        (true, _) => format!(
            "the {3} {0} points to is mutably borrowed by {1} through {4}; {2} can't be used while the borrow is live",
            place, t, r, noun, via),
        (false, true) => format!(
            "the {2} {0} points to is immutably borrowed by {1} through {3}",
            place, t, noun, via),
        (false, false) => format!("the {2} {0} points to is immutably borrowed by {1}", place, t, noun),
    }
}

// Where the borrow of event_dot_lend_deep ends.
pub fn event_dot_reacquire_deep(pointer: &str, borrower: &String, holds_value: bool) -> String {
    let place = styled_name_html(pointer);
    format!("{1} no longer borrows the {2} {0} points to", place, styled_name_html(borrower), held(holds_value))
}

// Lender's dot where a reference copied out of a value that holds the
// borrow ends (`n` in `while let Some(n) = it.next()`, #575): n's part
// of the borrow is given back, but `holders` (`it`) still hold it, so
// the lender is still borrowed.
// `of_ref_var`: the lender is a reference variable x borrowed itself
// (`look(&x)` while `let rr = &x;` is live, #974), as in
// event_dot_static_lend_ref_var: "x is no longer borrowed by look, …".
pub fn event_dot_reacquire_still_borrowed(my_name: &String, from_name: &String, holders: &[String], mutable: bool, holds_value: bool, of_ref_var: bool) -> String {
    let holders: Vec<String> = holders.iter()
        .map(|n| if n == LOOP_ITERATOR_HOLDER { n.clone() } else { styled_name_html(n) })
        .collect();
    let subject = if of_ref_var {
        styled_name_html(my_name)
    } else {
        format!("{}'s {}", styled_name_html(my_name), held(holds_value))
    };
    format!(
        "{0} is no longer borrowed by {1}, but is still {2} borrowed by {3}",
        subject,
        styled_name_html(from_name),
        if mutable { "mutably" } else { "immutably" },
        holders.join(" and "),
    )
}

/// `event_dot_reacquire_still_borrowed` on a reference's column, for a
/// borrow of what it points to (`r = &*m; let r2 = r;`, r2's end on a row
/// above r's in a `match` arm, #1527): "the resource m points to is no
/// longer borrowed by r2, but is still immutably borrowed by r".
pub fn event_dot_reacquire_through_ref_still_borrowed(ref_name: &String, from_name: &String, holders: &[String], mutable: bool, pointee_copy: bool) -> String {
    let holders: Vec<String> = holders.iter()
        .map(|n| if n == LOOP_ITERATOR_HOLDER { n.clone() } else { styled_name_html(n) })
        .collect();
    format!(
        "the {0} {1} points to is no longer borrowed by {2}, but is still {3} borrowed by {4}",
        held(pointee_copy),
        styled_name_html(ref_name),
        styled_name_html(from_name),
        if mutable { "mutably" } else { "immutably" },
        holders.join(" and "),
    )
}

/// A dot where one reference's borrow ends and a copy of it takes the
/// loan over (`Some(third) => ..` on `third: Option<&i32>`): the end
/// (`event_dot_reacquire_still_borrowed`, "v's resource is no longer
/// borrowed by third, but is still immutably borrowed by third₂") already
/// names the new borrower, so the lend's "v's resource is immutably
/// borrowed by third₂; v is read-only while the borrow is live" says it
/// twice (#1450). One line: the end, with the lend's restriction clause.
/// `None` unless `lend` lends the same subject, the same way, to one of
/// the holders `still` names.
pub fn still_borrowed_with_lend<'a>(still: &'a str, lend: &'a str) -> Option<String> {
    let (subject, rest) = still.split_once(" is no longer borrowed by ")?;
    let (_, kind_holders) = rest.split_once(", but is still ")?;
    let (kind, holders) = kind_holders.split_once(" borrowed by ")?;
    // The clause after "; " starts with the lender's styled name (a bare
    // "; " also ends the escaped `&gt;` of every name).
    let split_clause = |s: &'a str| -> (&'a str, Option<&'a str>) {
        match s.find(&format!("; {}", SPAN_BEGIN)) {
            Some(i) => (&s[..i], Some(&s[i + 2..])),
            None => (s, None),
        }
    };
    // Already merged with one lend's clause (two holders, both lent here).
    let (holders, own_tail) = split_clause(holders);
    let lent_to = lend.strip_prefix(subject)?
        .strip_prefix(" is ")?
        .strip_prefix(kind)?
        .strip_prefix(" borrowed by ")?;
    let (holder, tail) = split_clause(lent_to);
    if !holders.split(" and ").any(|h| h == holder) {
        return None;
    }
    Some(match tail {
        Some(t) if own_tail != Some(t) => format!("{still}; {t}"),
        _ => still.to_owned(),
    })
}

// Source-side dot of a borrow stored somewhere RustViz draws no column
// for and can't name (`v.last_mut().unwrap().r = &x`; #282). The
// restriction on X is the same as for event_dot_static_lend /
// event_dot_mut_lend. `through_ref`: X is a reference, so what's
// borrowed is what X points to (Some(pointee_copy); see
// event_dot_lend_through_ref).
// `lender_holds_value`: X holds a "value" (Copy, or nothing to drop), not
// a "resource" (#484).
pub fn event_dot_lend_to_undrawn_place(my_name: &String, is_mut: bool, omit_read_only: bool, through_ref: Option<bool>, lender_holds_value: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let kind = if is_mut { "mutably" } else { "immutably" };
    let subject = match through_ref {
        Some(pointee_copy) => format!("the {} {} points to", held(pointee_copy), my_name_fmt),
        None => format!("{}'s {}", my_name_fmt, held(lender_holds_value)),
    };
    let base = format!(
        "{0} is {1} borrowed, and the reference is stored in a place that isn't drawn",
        subject, kind
    );
    if is_mut {
        format!("{0}; {1} can't be used while the borrow is live", base, my_name_fmt)
    } else if omit_read_only || through_ref.is_some() {
        base
    } else {
        format!("{0}; {1} is read-only while the borrow is live", base, my_name_fmt)
    }
}

pub fn event_dot_skipped_field_use(field: &str, until: Option<&(String, String)>) -> String {
    let field = styled_name_html(field);
    let restriction = if let Some((lender, holder)) = until {
        format!("The borrow checker keeps {} borrowed until the last use of {}.",
            styled_name_html(lender), styled_name_html(holder))
    } else {
        "The borrow checker still keeps the loan active.".to_owned()
    };
    format!("This path has no further use of {field}. {restriction}")
}

// 0   1
//     |
// o<--o
// |   |
// *-->o   the star event (&)
pub fn event_dot_static_return(my_name: &String) -> String {
    // update styling
    let my_name_fmt = styled_name_html(my_name);
    
    format!(
        "{0}'s immutable borrow ends",
        my_name_fmt
    )
}

// 0   1
//     |
// o<--o
// |
// *-->o   the star event (&mut)
pub fn event_dot_mut_return(my_name: &String) -> String {
    // update styling
    let my_name_fmt = styled_name_html(my_name);
    
    format!(
        "{0}'s mutable borrow ends",
        my_name_fmt
    )
}

// A dot that ends more than one of a reference's loans (`c = &y;` ends
// c's loan of `x` and its unused new loan of `y`, #803): name the lender
// of each, or the dot would say the same sentence twice.
pub fn event_dot_borrow_of_ends(my_name: &String, lender: &String, is_mut: bool) -> String {
    format!(
        "{0}'s {2} borrow of {1} ends",
        styled_name_html(my_name),
        styled_name_html(lender),
        if is_mut { "mutable" } else { "immutable" }
    )
}

/* The Event dot is the destination of an arrow, we typically follow the following format: 
   ... from <Resource Owner 1>
 */

// Copy of one element out of a resource: `let first = v[0];`. The
// element is copied; `holder` (or, when it is a reference, the resource
// it points to) still has all of its contents.
pub fn event_dot_copy_out_of_element(holder: &String, place: &String, holder_is_ref: bool, holds_value: bool) -> String {
    // `holds_value`: the holder (or the referent) needs no drop, so it
    // is a "value", not a "resource" (#484): `[[i32; 2]; 2]` is a value,
    // a `Vec<i32>` is a resource.
    if holder_is_ref {
        format!(
            "{0} is copied out of the {2} {1} points to",
            styled_name_html(place),
            styled_name_html(holder),
            held(holds_value)
        )
    } else {
        format!(
            "{0} is copied out of {1}'s {2}",
            styled_name_html(place),
            styled_name_html(holder),
            held(holds_value)
        )
    }
}

// `v[0]` / `ORIGIN.x` returned (#1052): only that element or field is
// copied to the caller; `holder` keeps all of its contents.
pub fn event_dot_copy_element_to_caller(holder: &String, place: &String, holder_is_ref: bool, holds_value: bool) -> String {
    format!("{} and returned to the caller", event_dot_copy_out_of_element(holder, place, holder_is_ref, holds_value))
}

// `&PRIMES` / `&mut TOTAL` / `&PRIMES[0]` returned (#1053): a reference to
// (part of) the static `holder` goes to the caller. Nothing is copied,
// and the borrow doesn't end in this function. `place` is the expression
// as written, with its `&` / `&mut `.
pub fn event_dot_static_ref_to_caller(holder: &String, place: &String) -> String {
    let (what, target) = match place.strip_prefix("&mut ") {
        Some(t) => ("a mutable reference", t),
        None => ("a reference", place.strip_prefix('&').unwrap_or(place)),
    };
    format!(
        "{what} to {0} is returned to the caller; the data it points to is not copied. {1} is a static, so the borrow can last for the whole program",
        styled_name_html(&target.trim().to_owned()),
        styled_name_html(holder)
    )
}

// In-place update of one element of a resource: `a[i] += 1;`. The
// element lives inside the resource `holder` owns (or, when `holder`
// is a reference, inside the resource it points to), so `holder`
// neither acquires a new resource nor drops its old one. `place` is
// the element as written (`v[i]`). An assignment `v[i] = x;` is not
// this: it reads like a plain assignment (`event_dot_copyable_assign`,
// `event_dot_owner_drop_at_reassign`, `event_dot_acquire`) with the
// place as the subject.
pub fn event_dot_write_element(holder: &String, place: &String, holder_is_ref: bool, holds_value: bool) -> String {
    // `*slots[0] += 10`: the element slots[0] is a reference (or Box);
    // the write goes through it to what it points to (#396). The
    // collection's own resource isn't what changes. `holds_value` is
    // about that pointee here.
    if let Some(elem) = place.strip_prefix('*').map(|e| e.trim_start().to_owned()) {
        format!(
            "the {2} {0} points to is modified through {1}",
            styled_name_html(&elem),
            styled_name_html(place),
            held(holds_value)
        )
    } else if holder_is_ref {
        format!(
            "the {2} {0} points to is modified through {1}",
            styled_name_html(holder),
            styled_name_html(place),
            held(holds_value)
        )
    } else {
        format!(
            "{0}'s {2} is modified through {1}",
            styled_name_html(holder),
            styled_name_html(place),
            held(holds_value)
        )
    }
}

// 1   0        1   0
// |            |   
// o-->*   or   o-->*     the star event
// |   |            |
pub fn event_dot_acquire_value(my_name: &String) -> String {
    format!("{0} is bound to a value", styled_name_html(my_name))
}

// The variable of a `for` loop over a collection moved into the loop
// (`for w in words`, `words: Vec<String>`): `words` goes into the loop's
// iterator, and each iteration moves one element out of it (#850).
pub fn event_dot_acquire_loop_element(my_name: &String, collection: &String) -> String {
    format!(
        "{0} takes ownership of an element of {1}",
        styled_name_html(my_name),
        styled_name_html(collection)
    )
}

// The same with Copy elements (`for y in ys`, `ys: Vec<i32>` or
// `Vec<&String>`): the collection is moved into the iterator, and each
// iteration gives y a copy of one element (#1372).
pub fn event_dot_acquire_loop_element_copy(my_name: &String, collection: &String) -> String {
    format!(
        "{0} is bound to a copy of an element of {1}",
        styled_name_html(my_name),
        styled_name_html(collection)
    )
}

// The same with `&mut` elements (`v: Vec<&mut String>`): r is a
// reference, which never owns; each iteration moves one out (#1372).
pub fn event_dot_acquire_loop_element_ref(my_name: &String, collection: &String) -> String {
    format!(
        "{0} is bound to a mutable reference moved out of {1}",
        styled_name_html(my_name),
        styled_name_html(collection)
    )
}

// `for (s, k) in names` (#1390): "the `.0` of each element of names",
// or "each element of v" for the whole element (`for &y in &v`).
pub fn element_part(element: &str, path: &str, collection: &str) -> String {
    if path.is_empty() {
        format!("{} of {}", element, collection)
    } else {
        format!("the `{}` of {} of {}", path, element, collection)
    }
}

// A binding of a destructuring `for` head (`for (s, k) in names`,
// `for &(a, b) in &pairs`; #1390): what it gets from each element.
pub fn event_dot_acquire_loop_element_part(my_name: &String, collection: &String, path: &str, copy: bool, is_ref: bool) -> String {
    let part = element_part("an element", path, &styled_name_html(collection));
    let name = styled_name_html(my_name);
    if copy {
        format!("{} is bound to a copy of {}", name, part)
    } else if is_ref {
        format!("{} is bound to a mutable reference moved out of {}", name, part)
    } else {
        format!("{} takes ownership of {}", name, part)
    }
}

pub fn event_dot_acquire(my_name: &String) -> String {
    // update styling
    let my_name_fmt = styled_name_html(my_name);

    format!(
        "{0} acquires ownership of a resource",
        my_name_fmt
    )
}

// Acquire of a temporary that a `let` borrows (`let r =
// &String::from("a");`, #400). Without a `let`, a temporary is dropped
// at the end of its statement; borrowing it in a `let` extends its
// lifetime to the end of the enclosing block, which is why it has a
// column until then.
pub fn event_dot_temporary_acquire(my_name: &String) -> String {
    format!(
        "{0} acquires ownership of a resource. This temporary value is borrowed by a let, so it lives until the end of the enclosing block, not just to the end of the statement",
        styled_name_html(my_name)
    )
}

// Same Acquire event shape, but the destination column holds a Copy
// type (i32, bool, etc. — no heap, no ownership semantics) and the
// source is Anonymous (a literal, an arithmetic expression, or a
// macro-internal expansion). Avoids the misleading "ownership"
// language for primitives. Used for both fresh `let n = 5;` bindings
// and reassignments like `n += 1;`.
pub fn event_dot_acquire_copyable(my_name: &String) -> String {
    let my_name_fmt = styled_name_html(my_name);

    format!(
        "{0} is bound to a copyable value",
        my_name_fmt
    )
}

// A Copy-typed place that already holds a value is assigned again
// (`n += 1;`, `p.x = 5;`, `n = m;`). Nothing is acquired or
// initialized: the old value is overwritten in place (#178).
// `r.n = 2;` through a reference to a local struct: the field column
// `s.n` is assigned a new value, reached through the place `r.n` (#854).
pub fn event_dot_assign_through(field: &str, place: &str) -> String {
    format!(
        "{0} is assigned a new value through {1}",
        styled_name_html(&field.to_owned()),
        styled_name_html(&place.to_owned())
    )
}

pub fn event_dot_copyable_assign(my_name: &String) -> String {
    format!("{0} is assigned a new value", styled_name_html(my_name))
}

/// A MIR store through a reference changes the referent, not its holder.
pub(crate) fn event_dot_reference_store(write: &crate::facts::value_flow::ReferenceWrite, conditional: bool) -> String {
    let place = styled_name_html(&write.place);
    let reference = styled_name_html(&write.reference);
    let target = write.referent.as_ref().map(|name| styled_name_html(name));
    let mut text = if write.update && target.is_none() && write.passed_as.is_some() {
        format!("{place} is modified through {reference}")
    } else if write.update {
        format!("{} is modified through {reference} (at {place})",
            target.unwrap_or_else(|| format!("The value at {place}")))
    } else {
        let target = target.filter(|_| write.referent.as_ref() != Some(&write.place))
            .map(|name| format!(", changing {name}")).unwrap_or_default();
        format!("{place} is assigned a new value through {reference}{target}")
    };
    match &write.passed_as {
        // (A reference made from a parameter that has since been repointed
        // still points where the parameter pointed then.)
        Some((param, repointed)) => {
            let param = styled_name_html(param);
            text.push_str(&format!(", in the caller's value passed as {param}"));
            if *repointed { text.push_str(&format!(" ({reference} still points there, not where {param} points now)")); }
        }
        None if write.caller_referent => text.push_str(" in the caller's value"),
        None => {}
    }
    if write.drops_old {
        text.push_str("; the old value is dropped and the new one stored there");
    }
    if conditional { format!("When this assignment runs, {text}") } else { text }
}

pub fn event_dot_copyable_assign_copy(my_name: &String, from_name: &String) -> String {
    format!(
        "{0} is assigned a copy of {1}",
        styled_name_html(my_name),
        styled_name_html(from_name)
    )
}

// A reference variable that already holds a reference is assigned
// another one (#414): r was initialized earlier, so this is not an
// initialization. `from` is where the new value comes from, `copied`
// whether it was copied (`&T` is Copy) or moved (`&mut T`).
// - `r = s;`, s: `&T`: the reference in s is copied; what it points
//   to isn't (the counterpart of "s's reference is copied (not the
//   resource it points to)" on s's column).
// - `r = s;`, s: `&mut T`: the reference is moved out of s (the arrow
//   says "Move from s to r"; like any place assignment, the dot reads
//   like `r = s`, with no "(moved out of s)", #650).
// - `r = first(..);`: the call's result. Not "the reference first
//   returns": while shadowing bindings share a column (#173), the
//   result can be a new binding's non-reference value
//   (`let spaces = "  "; let spaces = spaces.len();`).
// None for any other source; the caller keeps its usual wording.
pub fn event_dot_ref_assign(my_name: &String, from: &ResourceAccessPoint, copied: bool, is_mut: bool) -> Option<String> {
    let r = styled_name_html(my_name);
    let f = styled_name_html(from.name());
    let kind = if is_mut { "mutable" } else { "immutable" };
    if from.is_fn() {
        Some(format!("{0} is assigned the result of {1}", r, f))
    } else if from.is_ref() && copied {
        Some(format!("{0} is assigned a copy of {1}'s reference", r, f))
    } else if from.is_ref() {
        Some(format!("{0} is assigned {1}'s {2} reference", r, f, kind))
    } else {
        None
    }
}

pub(crate) fn event_dot_shared_field_reborrow(dest: &ResourceAccessPoint, src: &ResourceAccessPoint) -> String {
    let field = styled_name_html(dest.name());
    let source = styled_name_html(src.name());
    let holds = state_static_ref_full_privilege(dest.name(), dest.points_to_copy());
    format!("{field} is assigned a shared reborrow through {source}. {holds}")
}

// Acquire whose destination column is a reference variable
// (`let s: &str = "hi";`, `let r2 = r;` for r: &mut T). A
// reference never owns what it points to, so "acquires ownership"
// would be false; say what the variable is bound to instead.
pub fn event_dot_ref_acquire(my_name: &String, is_mut: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    if is_mut {
        format!("{0} is bound to a mutable reference", my_name_fmt)
    } else {
        format!("{0} is bound to an immutable reference", my_name_fmt)
    }
}

// What a reference that may point into any of several variables'
// resources points into (`for x in a.iter_mut().chain(b.iter_mut())`;
// #1082): "the resource a or b points to", "a's or b's resource", or
// each one in turn when they differ ("a's resource or the value b
// points to"). Each holder: (name, is a reference, holds a value).
fn one_of_holders(alts: &[(String, bool, bool)]) -> String {
    fn or_join(items: &[String]) -> String {
        match items {
            [init @ .., last] if !init.is_empty() => format!("{} or {}", init.join(", "), last),
            _ => items.join(""),
        }
    }
    match alts {
        [(_, is_ref, value), rest @ ..] if rest.iter().all(|(_, r, v)| r == is_ref && v == value) => {
            let names: Vec<String> = alts.iter().map(|(n, ..)| n.clone()).collect();
            if *is_ref {
                format!("the {} {} points to", held(*value), or_list(&names))
            } else {
                let owners: Vec<String> = names.iter().map(|n| format!("{}'s", styled_name_html(n))).collect();
                format!("{} {}", or_join(&owners), held(*value))
            }
        }
        _ => {
            let each: Vec<String> = alts.iter().map(|(n, is_ref, value)| holder_phrase(n, *is_ref, *value)).collect();
            or_join(&each)
        }
    }
}

// "the resource a points to" / "a's resource".
fn holder_phrase(holder: &String, holder_is_ref: bool, holds_value: bool) -> String {
    if holder_is_ref {
        format!("the {} {} points to", held(holds_value), styled_name_html(holder))
    } else {
        format!("{}'s {}", styled_name_html(holder), held(holds_value))
    }
}

// `*x += 1` drawn on a's column with x from `a.iter_mut().chain(b.iter_mut())`
// (#1082): x points into a's resource on the iterations over a and into
// b's on the others, so the write goes into a's only on some of them.
pub fn event_dot_write_element_one_of(holder: &String, place: &String, holder_is_ref: bool, holds_value: bool, ptr: &String, alts: &[(String, bool, bool)]) -> String {
    format!(
        "{} is modified through {} when {} points into it ({} points into {})",
        holder_phrase(holder, holder_is_ref, holds_value),
        styled_name_html(place),
        styled_name_html(ptr),
        styled_name_html(ptr),
        one_of_holders(alts)
    )
}

// An assignment through such an x (`*x = 0`), drawn on a's column: the
// assignment's own text `msg`, and when it lands there.
pub fn event_dot_write_one_of(msg: String, holder: &String, holder_is_ref: bool, holds_value: bool, ptr: &String, alts: &[(String, bool, bool)]) -> String {
    format!(
        "{}, when {} points into {} ({} points into {})",
        msg,
        styled_name_html(ptr),
        holder_phrase(holder, holder_is_ref, holds_value),
        styled_name_html(ptr),
        one_of_holders(alts)
    )
}

// In-place update through a dereference: `*r += 1;`, `r.f += 1;`. The
// place `*r` / `r.f` is (part of) what r points to (owned by r's lender,
// or by the Box), so nothing is acquired; the existing resource is
// modified. `ref_name` is r, `deref_name` is *r / r.f. `pointee_copy`:
// r is a reference to a Copy type (`&mut i32`), so what it points to is
// a "value", as on the lender's own column (#312). An assignment
// `*r = v` / `r.f = v` reads like a plain assignment instead (the place
// is the subject; see `event_dot_copyable_assign` and friends).
pub fn event_dot_write_through_deref(ref_name: &String, deref_name: &String, pointee_copy: bool) -> String {
    format!(
        "the {2} {0} points to is modified through {1}",
        styled_name_html(ref_name),
        styled_name_html(deref_name),
        held(pointee_copy)
    )
}

// `*r` returned with r a reference (`r: &i32`): the caller gets a copy
// of the value r points to, not a reference to it (#670). `**y` reads
// the value behind the reference y points to.
// `&self.s` / `&mut p.items[0]` returned (#784): a new reference to a
// place reached through the reference `r`. `place` is the expression as
// written, with its `&` / `&mut`. The data isn't copied, and `r`'s
// borrow goes on with the reference.
// `place` can also be one of the forms below (#1078).
pub fn event_dot_reborrow_to_caller(ref_name: &String, place: &String) -> String {
    let (what, target) = match place.strip_prefix("&mut ") {
        Some(t) => ("a mutable reference", t),
        None => ("a reference", place.strip_prefix('&').unwrap_or(place)),
    };
    let tail = "is returned to the caller; the data it points to is not copied";
    if let Some(call) = target.strip_prefix(REBORROW_VIA_CALL) {
        let (method, into) = call.split_once(REBORROW_THROUGH).unwrap_or((call, ref_name));
        return format!(
            "{what} into {0} (from {1}), reborrowed through {2}, {tail}",
            styled_name_html(&into.to_owned()),
            styled_name_html(&method.to_owned()),
            styled_name_html(ref_name)
        );
    }
    let (target, through) = match target.split_once(REBORROW_THROUGH) {
        Some((t, through)) => (t, through.to_owned()),
        None => (target, ref_name.to_owned()),
    };
    format!(
        "{what} to {0}, reborrowed through {1}, {tail}",
        styled_name_html(&target.trim().to_owned()),
        styled_name_html(&through)
    )
}

pub fn aggregate_reference_return(direct: Option<(&String, &String)>, mutable: bool) -> String {
    let what = if mutable { "a mutable reference" } else { "a reference" };
    let reference = match direct {
        Some((target, through)) => format!("{what} to {}, reborrowed through {}", styled_name_html(target), styled_name_html(through)),
        None => what.to_owned(),
    };
    format!("If this operand reaches the returned value, the caller receives {reference}, not the resource it points to. The data it points to is not copied")
}

pub fn aggregate_reservation(through: &String, holder: &String) -> String {
    format!("A mutable reborrow through {} is reserved for {}. Shared reads are allowed while the remaining operands are evaluated. Exclusive access begins at activation",
        styled_name_html(through), styled_name_html(holder))
}

pub fn aggregate_arm_borrow(lender: &str, holder: &String, mutable: bool, conditional: bool) -> String {
    let path = if conditional { "If this operand is selected, " } else { "" };
    let kind = if mutable { "mutable" } else { "shared" };
    format!("{path}{} holds a {kind} borrow of {}. The borrow checker keeps the borrowed place restricted while {} is in use",
        styled_name_html(holder), lender, styled_name_html(holder))
}

pub fn closure_result_borrow(lender: &str, holder: &str, call: Option<&str>, mutable: bool, of_ref_var: bool) -> String {
    let lender = styled_name_html(lender);
    let holder = styled_name_html(holder);
    let call = call.map_or_else(|| "the call".to_owned(), styled_name_html);
    let place = if of_ref_var { format!("the binding {lender}") } else { lender };
    let kind = if mutable { "mutable" } else { "shared" };
    format!("After {call} returns, {holder} may hold a reference from the closure argument. The borrow checker keeps the {kind} borrow of {place} live while {holder} is in use")
}

pub(crate) fn conditional_loan_end(holder: &str, place: &str, kind: &str) -> String {
    let holder = styled_name_html(holder);
    format!("If {holder} holds a {kind} borrow affecting {place}, that borrow ends here. It no longer restricts access to {place}")
}

pub fn conditional_aggregate_end(holder: &String, lender: &str) -> String {
    format!("If {} holds the borrow of {}, that borrow ends here", styled_name_html(holder), lender)
}

/// Marks, in the place of a returned reborrow (`DerefField`), a
/// reference a call returned rather than a place written out.
const REBORROW_VIA_CALL: char = '\u{1e}';
/// Separates, in the place of a returned reborrow, the place from the
/// reference it is reborrowed through when that isn't the column's own.
const REBORROW_THROUGH: char = '\u{1f}';

/// `v.get_mut(0).unwrap()` returned with `v` a reference: the place
/// `event_dot_reborrow_to_caller` reads as "a mutable reference into
/// v (from get_mut), reborrowed through v" (#1078). `into` is the
/// place the call borrows (`v`, `self.items`).
pub fn reborrow_place_via_call(is_mut: bool, method: &str, into: &str) -> String {
    format!("{}{REBORROW_VIA_CALL}{method}{REBORROW_THROUGH}{into}", if is_mut { "&mut " } else { "&" })
}

/// A place `reborrow_place_via_call` / `reborrow_place_through` made, as
/// a tooltip names it: the reference a call returned (`Some(id(r))` in
/// an `if let`'s scrutinee, `Some(x.trim())`) is "the reference id
/// returns", not the encoded place, whose separators aren't even valid
/// XML characters (#1563). Any other place is itself.
pub fn displayed_place(place: &str) -> String {
    if let Some((_, call)) = place.split_once(REBORROW_VIA_CALL) {
        let method = call.split(REBORROW_THROUGH).next().unwrap_or(call);
        return format!("the reference {} returns", method);
    }
    place.split(REBORROW_THROUGH).next().unwrap_or(place).to_owned()
}

/// `&v[0][1]` returned with `v[0]` a reference stored in what `v`
/// points to: `place` (`&v[0][1]`, with its `&`) is reborrowed through
/// `through` (`v[0]`), not through the column's own reference (#1078).
pub fn reborrow_place_through(place: &str, through: &str) -> String {
    format!("{place}{REBORROW_THROUGH}{through}")
}

pub fn event_dot_copy_deref_to_caller(ref_name: &String, place: &String) -> String {
    let depth = place.chars().take_while(|c| *c == '*').count();
    match depth {
        0 | 1 => format!(
            "a copy of the value {0} points to is returned to the caller",
            styled_name_html(ref_name)
        ),
        2 => format!(
            "a copy of {0}, the value behind the reference {1} points to, is returned to the caller",
            styled_name_html(place),
            styled_name_html(ref_name)
        ),
        _ => format!(
            "a copy of {0}, the value reached by following {1}'s references, is returned to the caller",
            styled_name_html(place),
            styled_name_html(ref_name)
        ),
    }
}

// Copy out of a field reached through a reference: `let a = p.x;`
// with p: &P. The value is read from what p points to (which p
// doesn't own), so it's phrased like the write case above, including
// "value" when p points to a Copy type (#312).
pub fn event_dot_copy_through_deref_field(ref_name: &String, place: &String, target_name: &String, pointee_copy: bool) -> String {
    let place = &displayed_place(place);
    if place.starts_with("**") {
        return format!("{}'s value is copied to {}", styled_name_html(place), styled_name_html(target_name));
    }
    format!(
        "the {3} {0} points to is read through {1} (copied to {2})",
        styled_name_html(ref_name),
        styled_name_html(place),
        styled_name_html(target_name),
        held(pointee_copy)
    )
}

// 1   0        1   0
// |            |   
// o-->*   or   o-->*     the star event
// |   |            |
pub fn event_dot_copy_from(my_name: &String, target_name: &String) -> String {
    format!(
        "{0} is initialized with a copy of {1}",
        my_name,
        target_name
    )
}

// A pattern binds a copy of a value inside `target_name` (`if let
// Some(x) = opt` with opt: Option<i32>, `Fruit::Apple(z) =>` on `match
// x`): the binding gets the payload, not all of opt (#866). "a value":
// a pattern can bind several (`Pair(a, b)`).
pub fn event_dot_copy_from_inside(my_name: &String, target_name: &String) -> String {
    format!(
        "{0} is initialized with a copy of a value inside {1}",
        my_name,
        target_name
    )
}

// A `&` sub-pattern binds a copy of the value a reference stored inside
// `target_name` points to (`let Some(&y) = orr` with orr: Option<&i32>):
// y gets a copy of the i32 behind the reference, which is not inside orr
// (#874). `part`: the binding is a value inside that one (`Some(&(a,
// b))`).
pub fn event_dot_copy_from_pointee(my_name: &String, target_name: &String, part: bool) -> String {
    if part {
        format!("{0} is initialized with a copy of a value inside the value a reference inside {1} points to", my_name, target_name)
    } else {
        format!("{0} is initialized with a copy of the value a reference inside {1} points to", my_name, target_name)
    }
}

// `if let Some(&x) = v.get(0)`: x gets a copy of the value the reference
// the call returned (inside an Option) points to, not the call's result
// or a value inside it (#874). The wrapper is worded as in
// `event_dot_init_from_call`.
pub fn event_dot_copy_pointee_of_call(my_name: &String, callee: &String, inside: Option<&str>, part: bool, is_call: bool, constructor: bool) -> String {
    let reference = reference_inside_call(callee, callee, inside, is_call, constructor);
    if part {
        format!("{0} is initialized with a copy of a value inside the value pointed to by {1}", my_name, reference)
    } else {
        format!("{0} is initialized with a copy of the value pointed to by {1}", my_name, reference)
    }
}

/// "the reference inside the Option get() returns": where a `&`
/// sub-pattern on a call's result finds its reference (#874). `shown` is
/// the callee as displayed (styled or not), `callee` its plain name.
fn reference_inside_call(shown: &str, callee: &str, inside: Option<&str>, is_call: bool, constructor: bool) -> String {
    if constructor {
        return format!("the reference inside {}", ctor_value_phrase(callee));
    }
    if !is_call {
        return "a reference inside this value".to_owned();
    }
    match inside {
        Some(w @ ("Ok" | "Some")) => format!("the reference inside the {} that {}() returns", w, shown),
        Some(w) if !w.is_empty() => format!("the reference inside the {} {}() returns", w, shown),
        _ => format!("a reference inside the value {}() returns", shown),
    }
}

pub fn event_dot_copyable_assign_copy_inside(my_name: &String, from_name: &String) -> String {
    format!(
        "{0} is assigned a copy of a value inside {1}",
        styled_name_html(my_name),
        styled_name_html(from_name)
    )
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
    let name = styled_name_html(&f.name);
    if f.operator { format!("The {name} operator") } else { name }
}

pub fn event_dot_init_from_call_in_ctor(my_name: &str, f: &Function, ctor: &str) -> String {
    let callee = &f.name;
    let value = if f.inline_closure {
        function_result_value(f)
    } else {
        match f.cast_to.as_deref() {
            Some(ty) => format!("the value {callee}() returns, converted to {ty}"),
            None => format!("the value {callee}() returns"),
        }
    };
    format!("{} is initialized with {} holding {}", my_name, ctor_value_phrase(ctor), value)
}

pub fn event_dot_init_from_call(my_name: &String, callee: &String, cast_to: Option<&str>, inside: Option<&str>, constructor: bool) -> String {
    match inside {
        Some("") => return event_dot_acquire_copyable(my_name),
        // A constructor written in the pattern's scrutinee (`Some(5)`)
        // isn't a call that "returns" (#758).
        Some(_) if constructor => {
            return format!("{my_name} is initialized with the value inside {}", ctor_value_phrase(callee));
        }
        Some(w @ ("Ok" | "Some")) => return format!("{0} is initialized with the value inside the {2} that {1}() returns", my_name, callee, w),
        Some(w) => return format!("{0} is initialized with the value inside the {2} {1}() returns", my_name, callee, w),
        None => {}
    }
    if constructor {
        return format!("{my_name} is initialized with {}", ctor_value_phrase(callee));
    }
    match cast_to {
        Some(ty) => format!("{0} is initialized with the value {1}() returns, converted to {2}", my_name, callee, ty),
        None => format!("{0} is initialized with the value {1}() returns", my_name, callee),
    }
}

// 0   1
//     |
// *<--o   the star event (&mut)
// |   |
// `holds_value`: the lender is a Copy-typed owner (#274).
pub fn event_dot_mut_borrow(my_name: &String, holds_value: bool) -> String {
    // update styling
    let my_name_fmt = styled_name_html(my_name);
    
    format!(
        "{0} mutably borrows a {1}",
        my_name_fmt, held(holds_value)
    )
}

// A shared reference holding a mutable loan (`let r: &String = &mut
// s;`, `let r = downgrade(&mut s);` with `fn(&mut String) -> &str`):
// r gives only shared access (which can still mutate through a `Cell`,
// #1655), but s stays mutably borrowed while r is live (#1122).
pub fn event_dot_mut_borrow_by_shared_ref(my_name: &String, holds_value: bool) -> String {
    format!(
        "{0} is a shared reference made from a mutable borrow of a {1}: {0} only gives shared access to it, but the borrow stays mutable while {0} is live",
        styled_name_html(my_name), held(holds_value)
    )
}

// `let first = &*r;` with `r = &mut a`, then `r = &mut b;` while first is
// still used (#1182): first's own borrow is immutable, but its use keeps
// r's old mutable loan of a alive, so its end gives a back.
pub fn event_dot_reborrow_kept_mut_loan(my_name: &String, through: &str, lender: &str) -> String {
    format!(
        "{0}'s immutable borrow ends. {0} was made through {1}'s mutable borrow of {2}, which lasts as long as {0} is used, so {2} is mutably borrowed until here",
        styled_name_html(my_name), styled_name_html(&through.to_owned()), styled_name_html(&lender.to_owned())
    )
}

// A `&mut` holding a shared loan (`let r = &mut &x;`): r points to a
// temporary (the `&x` reference) that shares x (#1131).
pub fn event_dot_static_borrow_by_mut_ref(my_name: &String, holds_value: bool) -> String {
    format!(
        "{0} mutably borrows a temporary that immutably borrows a {1}",
        styled_name_html(my_name), held(holds_value)
    )
}

// Its end: r's own borrow of the temporary ends with the shared one.
pub fn event_dot_mut_ref_return_of_shared(my_name: &String) -> String {
    format!("{0}'s borrow ends", styled_name_html(my_name))
}

// 0   1
//     |
// *<--o   the star event (&)
// |   |
pub fn event_dot_static_borrow(my_name: &String, holds_value: bool) -> String {
    // update styling
    let my_name_fmt = styled_name_html(my_name);
    
    format!(
        "{0} immutably borrows a {1}",
        my_name_fmt, held(holds_value)
    )
}

// ─── Closure capture variants ────────────────────────────────────
//
// Used when the `to`/`is` of an event is a closure binding. Wording
// emphasizes that the move/borrow is happening because the closure
// captured the upvar, not because the user wrote an explicit `let
// y = x` / `let r = &x`.

// Source dot for a `move`-captured upvar. Mirrors event_dot_move_to.
pub fn event_dot_capture_move_to_closure(my_name: &String, target_name: &String, holds_value: bool) -> String {
    format!(
        "{0}'s {2} is captured (moved) by closure {1}",
        styled_name_html(my_name), styled_name_html(target_name), held(holds_value)
    )
}

// Source dot for a `&mut` reference a `move` closure captures (`move ||
// r.push('!')`, #1148): the reference moves into the closure, which
// holds the borrow from then on; the data it points to stays put.
pub fn event_dot_capture_move_ref_to_closure(my_name: &String, target_name: &String) -> String {
    format!(
        "{0}'s reference is captured (moved) by closure {1}; the data it points to is not moved",
        styled_name_html(my_name), styled_name_html(target_name)
    )
}

// Source dot for a Copy upvar captured by value (`move || m + 1`
// with m: i32; #311). The closure gets its own copy, so the upvar
// stays usable and the closure has nothing of it to drop. A `&T` is
// Copy too: the closure gets a copy of the reference, and the data it
// points to isn't copied.
pub fn event_dot_capture_copy_to_closure(my_name: &String, target_name: &String, is_ref: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let target_fmt = styled_name_html(target_name);
    if is_ref {
        format!(
            "{0}'s reference is captured (copied) by closure {1}; the data it points to is not copied",
            my_name_fmt, target_fmt
        )
    } else {
        format!(
            "{0}'s value is captured (copied) by closure {1}",
            my_name_fmt, target_fmt
        )
    }
}

// Source dot for an immutably captured upvar. Mirrors event_dot_static_lend.
pub fn event_dot_capture_static_lend_to_closure(my_name: &String, target_name: &String, holds_value: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let target_fmt = styled_name_html(target_name);
    format!(
        "{0}'s {2} is captured (immutably borrowed) by closure {1}",
        my_name_fmt, target_fmt, held(holds_value)
    )
}

// Source dot for a reference variable a closure captures itself (`||
// println!("{}", r)`: the macro takes `&r`; #1180), not the place it
// points to. Like `&r` (#925): r is borrowed; r owns nothing.
pub fn event_dot_capture_ref_var_to_closure(ref_name: &String, target_name: &String, mutable: bool) -> String {
    let r = styled_name_html(ref_name);
    let c = styled_name_html(target_name);
    if mutable {
        format!("{0} is captured (mutably borrowed) by closure {1}; {0} can't be used while the borrow is live", r, c)
    } else {
        format!("{0} is captured (immutably borrowed) by closure {1}; {0} is read-only while the borrow is live", r, c)
    }
}

// Source dot for a mutably captured upvar. Mirrors event_dot_mut_lend.
pub fn event_dot_capture_mut_lend_to_closure(my_name: &String, target_name: &String, holds_value: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let target_fmt = styled_name_html(target_name);
    format!(
        "{0}'s {2} is captured (mutably borrowed) by closure {1}",
        my_name_fmt, target_fmt, held(holds_value)
    )
}

// Source dot on a reference r when a closure captures `*r` through it
// (`|| r.push('a')`, `|| r.len()`; #277): the closure reborrows what r
// points to. r owns nothing, so "r's resource is captured" was wrong.
// A `&mut` r can't be used while a mutable reborrow is live and is
// read-only during a shared one; a `&T` r was read-only already.
// `pointee_value`: what r points to is a value (Copy, or nothing to
// drop; #1163).
pub fn event_dot_capture_reborrow_through_ref(ref_name: &String, closure_name: &String, mutable: bool, pointee_value: bool) -> String {
    let base = format!(
        "the {3} {0} points to is captured by closure {1} ({2} reborrow through {0})",
        styled_name_html(ref_name),
        styled_name_html(closure_name),
        if mutable { "a mutable" } else { "an immutable" },
        held(pointee_value)
    );
    if mutable {
        format!("{0}; {1} can't be used while the borrow is live", base, styled_name_html(ref_name))
    } else {
        base
    }
}

// Combined tooltip for the closure binding's Bind-Acquire dot
// when one or more upvars are captured at the closure literal.
// `captures` lists (upvar_name, capture_kind_label) pairs in the
// order they were emitted by expr_visitor's Closure arm. Used in
// place of the per-capture closure-side dots, which would
// otherwise stack on the same (x,y) and mask each other.
pub fn event_dot_closure_bind_with_captures(
    my_name: &String,
    captures: &[(String, &'static str)],
) -> String {
    let my_name_fmt = styled_name_html(my_name);
    if captures.is_empty() {
        // Closure with no captures (e.g. `let f = || println!("hi")`).
        return format!("Closure {0} is bound", my_name_fmt);
    }
    let parts: Vec<String> = captures
        .iter()
        .map(|(name, kind)| format!("{} ({})", styled_name_html(name), kind))
        .collect();
    format!(
        "Closure {0} captures: {1}",
        my_name_fmt,
        parts.join(", ")
    )
}

// Dot where a closure variable is bound to the closure a call returned
// (`let g = keep(|| s.len());`, #686). `captures` are the references
// that closure holds which g keeps (see expr_visitor's
// `draw_kept_closure_borrows`), labelled as in
// event_dot_closure_bind_with_captures.
pub fn event_dot_closure_returned(
    my_name: &String,
    func: &String,
    captures: &[(String, &'static str)],
) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let func_fmt = styled_name_html(func);
    if captures.is_empty() {
        return format!("{0} is bound to the closure {1} returned", my_name_fmt, func_fmt);
    }
    let parts: Vec<String> = captures
        .iter()
        .map(|(name, kind)| {
            let how = if kind.starts_with("mutably") {
                "mutably"
            } else if kind.starts_with("uniquely") {
                // A unique immutable capture writes through a `&mut` variable.
                "uniquely"
            } else {
                "immutably"
            };
            format!("{} ({})", styled_name_html(name), how)
        })
        .collect();
    format!(
        "{0} is bound to the closure {1} returned, which borrows: {2}",
        my_name_fmt,
        func_fmt,
        parts.join(", ")
    )
}

// Closure-side dot when a `move`-captured upvar lands on `f`'s
// timeline. Mirrors event_dot_acquire.
pub fn event_dot_closure_capture_acquire(my_name: &String, from_name: &String, holds_value: bool) -> String {
    format!(
        "Closure {0} captures (moves) {1}'s {2}",
        styled_name_html(my_name), styled_name_html(from_name), held(holds_value)
    )
}

// Closure-side dot for an immutable capture. Mirrors event_dot_static_borrow.
pub fn event_dot_closure_capture_static_borrow(my_name: &String, from_name: &String) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let from_fmt = styled_name_html(from_name);
    format!(
        "Closure {0} captures an immutable reference to {1}",
        my_name_fmt, from_fmt
    )
}

// Closure-side dot for a mutable capture. Mirrors event_dot_mut_borrow.
pub fn event_dot_closure_capture_mut_borrow(my_name: &String, from_name: &String) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let from_fmt = styled_name_html(from_name);
    format!(
        "Closure {0} captures a mutable reference to {1}",
        my_name_fmt, from_fmt
    )
}

// 1   0
//     |
// o<--o
// |   |
// o-->*   the star event (&)
pub fn event_dot_static_reacquire(my_name: &String, holds_value: bool) -> String {
    // update styling
    let my_name_fmt = styled_name_html(my_name);
    
    format!(
        "{0}'s {1} is no longer immutably borrowed",
        my_name_fmt, held(holds_value)
    )
}

// 1   0
//     |
// o<--o
// |
// o-->*   the star event (&mut)
pub fn event_dot_mut_reacquire(my_name: &String, holds_value: bool) -> String {
    // update styling
    let my_name_fmt = styled_name_html(my_name);
    
    format!(
        "{0}'s {1} is no longer mutably borrowed",
        my_name_fmt, held(holds_value)
    )
}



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

pub(crate) fn call_constraint_borrow(via: &BorrowVia, from: &ResourceTy, to: &ResourceTy,
    mutable: bool, projected: Option<&str>,
) -> String {
    let lender = projected.map_or_else(|| styled_name_html(&from.name()), str::to_owned);
    let holder = styled_name_html(&to.name());
    let call = styled_name_html(&via.func);
    let kind = if mutable { "mutable" } else { "shared" };
    let mut title = format!("The borrow checker tracks a {kind} borrow of {lender} through {holder}");
    if via.carrier == ViaCarrier::StoredBy {
        title.push_str(&format!(" ({holder} isn't a reference itself). The signature of {call} can keep this loan active through {holder}."));
    } else {
        title.push_str(&arrow_borrow_via_call_suffix(&to.name(), &via.func, &via.lenders, via.also_unnamed,
            &via.tie, via.carrier, &via.passed_on, false));
    }
    if !title.ends_with('.') {
        title.push('.');
    }
    title.push_str(if mutable {
        " Other access to the borrowed place is restricted while this mutable borrow is live."
    } else {
        " While this shared borrow is live, you can't overwrite or move the borrowed place."
    });
    title
}

// Appended to the "Immutable borrow from s to w" / "Mutable borrow
// from s to w" arrow title when `w` is the reference a call returned
// (`let w = first_word(&s);`, #171): says why, via the lifetimes in the
// callee's signature. With several lenders the signature ties the
// result to several arguments (`longest(&a, &b)`): the borrow checker
// can't know which one it points into, so all of them stay borrowed
// for as long as the result is used.
fn arrow_borrow_via_call_suffix(to_name: &String, func: &String, lenders: &[String], also_unnamed: bool, tie: &ArgTie, carrier: ViaCarrier, passed_on: &[String], option_ref: bool) -> String {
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
            ": {0} points to {1}, but the borrow is of all of {2}, which stays borrowed while {0} is in use",
            to_fmt, func_fmt, whole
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
// data that lives for the whole program: a string literal (`let s:
// &str = "hi";`), a static (`let g = &GREETING;`), or what a static /
// const of reference type points to (`let g = GREETING;`). The mutable
// form arises for `&mut` to a `static mut`.
pub fn arrow_borrow_of_static_ends(from_name: &String, is_mut: bool, lender: &StaticLender) -> String {
    let what = match lender {
        StaticLender::Literal { noun } =>
            format!("the {0} ends ({0}s live for the whole program)", noun),
        StaticLender::Static(name) =>
            format!("the static {} ends (statics live for the whole program)", styled_name_html(name)),
        StaticLender::PointeeOfStatic(name) =>
            format!("what the static {} points to ends (it lives for the whole program)", styled_name_html(name)),
        StaticLender::PointeeOfConst(name) =>
            format!("what the constant {} points to ends (it lives for the whole program)", styled_name_html(name)),
        // Never drawn as an arrow (see the renderer).
        StaticLender::TupleTemporary =>
            "the temporary tuple ends".to_string(),
        StaticLender::PromotedConst(name) =>
            format!("the constant {} ends (Rust stores the borrowed value for the whole program)", styled_name_html(name)),
        // Never drawn as an arrow (the end has no reference to start from).
        StaticLender::LoopIterator { call } =>
            format!("the iterator {} returned ends", styled_name_html(call)),
        StaticLender::LoopHeadBorrow { .. } =>
            "the `for` loop's iterator ends".to_string(),
    };
    format!(
        "{0}'s {1}borrow of {2}",
        styled_name_html(from_name),
        if is_mut { "mutable " } else { "" },
        what
    )
}

// Call dot for a `&self` method whose receiver has interior mutability
// (`Cell`, `RefCell`, `Mutex`, atomics, `Rc<RefCell<T>>`; #203). At
// compile time this is an ordinary shared borrow: the borrow checker has
// no special case for these types (they're built on `UnsafeCell`).
// What's different is that the value inside can change through it, so
// "reads from" would be false for `c.set(2)`. For `RefCell::borrow_mut`
// the exclusivity a `&mut` would give is checked at runtime instead.
pub fn fn_dot_shared_borrow_interior_mut(fn_name: &String, my_name: &String, refcell_borrow_mut: bool) -> String {
    let f = styled_name_html(fn_name);
    let x = styled_name_html(my_name);
    if refcell_borrow_mut {
        format!(
            "{0} borrows {1} immutably (a shared borrow); exclusive access to its contents is checked at runtime (a second {0} while this one is live would panic)",
            f, x
        )
    } else {
        format!(
            "{0} borrows {1} immutably (a shared borrow); {1} has interior mutability, so its contents can change even through a shared borrow",
            f, x
        )
    }
}

// Call dot for a `&self` method called through a shared reference to a
// value with interior mutability (`r.set(2)` with `r: &Cell<i32>`,
// `r.borrow_mut()` with `r: &RefCell<T>`; #1149). "reads from r" would be
// false: the call can change what r points to. The text doesn't say the
// method itself changes it: `Cell::get` only copies the value out.
pub fn fn_dot_shared_ref_interior_mut(fn_name: &String, my_name: &String, refcell_borrow_mut: bool) -> String {
    let f = styled_name_html(fn_name);
    let r = styled_name_html(my_name);
    if refcell_borrow_mut {
        format!(
            "{0} takes a shared borrow through {1}. Exclusive access to its contents is checked at runtime (a second {0} while this one is live would panic)",
            f, r
        )
    } else {
        format!(
            "{0} takes a shared borrow through {1}. The borrowed value has interior mutability, so its contents can change",
            f, r
        )
    }
}

/* State messages: shows up on the vertical lines for every value/reference */

// The viable is no longer in the scope after this line.
pub fn state_out_of_scope(my_name: &String) -> String {
    // update styling
    let my_name_fmt = styled_name_html(my_name);
    
    format!(
        "{0} is out of scope",
        my_name_fmt
    )
}

// The resource is transferred on this line or before this line due to move,
// thus it is impossible to access this variable anymore. This is an invisible line in the timeline.
// `mutable`: a `let mut` binding can be assigned again; an immutable one
// never can (E0384).
pub fn state_value_moved(my_name: &String, mutable: bool) -> String {
    format!(
        "{0}'s value was moved, so {0} can't be used{1}",
        styled_name_html(my_name),
        if mutable { " until it's assigned again" } else { " anymore" }
    )
}

// Mutably borrowed, for a column holding a value with nothing to drop.
pub fn state_value_revoked(my_name: &String) -> String {
    format!("{0}'s value is mutably borrowed, so it cannot access the value", styled_name_html(my_name))
}

pub fn state_resource_moved(my_name: &String) -> String {
    // update styling
    let my_name_fmt = styled_name_html(my_name);
    
    format!(
        "{0}'s resource was moved, so {0} no longer has ownership",
        my_name_fmt
    )
}

// `state_resource_moved` for a reference variable whose reference was
// moved out (`let q2 = q;` with q: `&mut T`). A reference never had
// ownership, so there is none to lose; what's gone is the reference
// itself. Only shown for `let mut` bindings (the segment isn't drawn
// otherwise), which can be assigned a new reference (#292).
pub fn state_ref_moved(my_name: &String, is_mut: bool) -> String {
    format!(
        "{0}'s {1} was moved out, so {0} can't be used until it's assigned again",
        styled_name_html(my_name),
        if is_mut { "mutable reference" } else { "reference" }
    )
}

// temporarily no read or write access right to the resource, but eventually
// the privilege will come back. Occurs when mutably borrowed. The timeline
// draws `state_lent_out` on that segment instead (#722).
pub fn state_resource_revoked(my_name: &String) -> String {
    // update styling
    let my_name_fmt = styled_name_html(my_name);
    
    format!(
        "{0}'s resource is mutably borrowed, so it cannot access the resource",
        my_name_fmt,
    )
}

// This ResourceOwner is the unique object that holds the ownership to the underlying resource.
pub fn state_full_privilege(my_name: &String) -> String {
    // update styling
    let my_name_fmt = styled_name_html(my_name);

    format!(
        "{0} is the owner of the resource", //not necessarily write if let was used rather than let mut
        my_name_fmt
    )
}

// Dashed segment of a variable that has no value yet on this path:
// before a `let s;` is assigned in a branch, or before the branch of
// a `let s = if …` produces the value (#234).
pub fn state_uninitialized(my_name: &String) -> String {
    let my_name_fmt = styled_name_html(my_name);
    // A temporary a `let` extends through a branch (#1397).
    if is_temporary_name(my_name.split('.').next().unwrap_or("")) {
        return format!("{} hasn't been made yet: only the branch that borrows it makes it", my_name_fmt);
    }

    format!(
        "{0} has no value yet",
        my_name_fmt
    )
}

// Dashed segment of a let chain's scrutinee temporary before the `let`
// that makes it (`if k && let Ok(s) = make()`, #1386).
pub fn state_chain_temp_unmade(my_name: &String) -> String {
    format!(
        "{} hasn't been made yet: the let chain makes it only if its parts before the `let` match",
        styled_name_html(my_name)
    )
}

// `state_uninitialized` in a conditional that comes after one that
// assigned s in only some of its branches (#244): on the rows of an arm
// that hasn't assigned s, s holds a value on some paths only.
pub fn state_maybe_uninitialized(my_name: &String) -> String {
    // A temporary a `let` extends through a branch (#1397).
    if is_temporary_name(my_name.split('.').next().unwrap_or("")) {
        return format!(
            "{0} may not exist here: only some of the branches above make it",
            styled_name_html(my_name)
        );
    }
    format!(
        "{0} may have no value here: it was assigned in only some of the branches above",
        styled_name_html(my_name)
    )
}

// `state_maybe_uninitialized` where what may have left s with no value
// is a loop above that may have ended before assigning it (#786), not
// a conditional above (#1034).
pub fn state_maybe_uninitialized_after_loop(my_name: &String) -> String {
    format!(
        "{0} may have no value here: a loop above may have ended before assigning it",
        styled_name_html(my_name)
    )
}

/// How the tooltips name an arm: "if" / "else" / "if let" for an `if`,
/// the pattern for a `match` arm. `label` is the arm's label (see
/// `BranchType`).
fn arm_name_html(label: &str) -> String {
    let name = match label {
        "If" => "if".to_owned(),
        "Else" => "else".to_owned(),
        l if l == IF_LET_ARM => "if let".to_owned(),
        l => l.to_owned(),
    };
    styled_name_html(&name)
}

/// A dashed arm column that underlines the other arms' code on hover:
/// the rows belong to another arm, so this arm isn't running here (#626).
pub fn state_inactive_arm(label: &str) -> String {
    format!(
        "This segment is for the {} branch. The underlined code is not part of that branch.",
        arm_name_html(label)
    )
}

/// A dashed arm stretch that has no other arm's code to underline.
pub fn state_inactive_arm_unlit(label: &str) -> String {
    format!("This segment is for the {} branch.", arm_name_html(label))
}

/// The diagonal from the parent's column into an arm's column. It
/// underlines nothing (#843).
pub fn state_arm_split(label: &str) -> String {
    format!("This segment leads into the {} branch.", arm_name_html(label))
}

/// The diagonal from an arm's column to the join (#843).
pub fn state_arm_join(label: &str) -> String {
    format!(
        "This segment leads from the {} branch to where the branches join.",
        arm_name_html(label)
    )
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


pub fn event_dot_assignment_join(name: &str, drops: bool) -> String {
    let me = styled_name_html(name);
    let scope_end = if drops { format!(" If {me} still holds the assigned value at scope end, it is dropped there.") } else { String::new() };
    format!("{me} may have no value when this block ends. The borrow checker considers the break as well as fallthrough. It can't prove that {me} holds an assigned value on both, so {me} can't be used here.{scope_end}")
}

pub fn event_dot_skipped_assignment_join(name: &str) -> String {
    let me = styled_name_html(name);
    format!("The borrow checker considers the break as well as fallthrough, so {me} may have no value when this block ends and can't be used here. At runtime the block skips the assignment.")
}

pub fn event_dot_skipped_reassignment(name: &str) -> String {
    skipped_reassignment(&styled_name_html(name))
}

fn skipped_reassignment(name: &str) -> String {
    format!("The borrow checker treats {name} as assigned on this path. The assignment is skipped at runtime.")
}

pub fn state_maybe_init(name: &str, cell: &crate::facts::table::Cell) -> String {
    let Some(mixed) = cell.mixed_init else { return state_maybe(name, cell.cause) };
    let moved = match (mixed.imaginary_move, mixed.whole_move) {
        (true, true) => "also considers a move on an unreachable path",
        (true, false) => "also considers a move of part of it on an unreachable path",
        (_, true) => "also considers paths on which it may have been moved out",
        (_, false) => "also considers paths on which part of it may have been moved out",
    };
    let me = styled_name_html(name);
    if !mixed.may_hold_value {
        let movement = match (mixed.imaginary_move, mixed.whole_move) {
            (true, true) => "a move on an unreachable path",
            (true, false) => "a partial move on an unreachable path",
            (_, true) => "moves",
            (_, false) => "partial moves",
        };
        return format!("{me} has no value here. The borrow checker considers both skipped assignments and {movement}, so {me} can't be used here");
    }
    let runtime = if mixed.imaginary_move && mixed.may_hold_value_at_runtime {
        " It can still hold a value at runtime."
    } else {
        ""
    };
    format!("{me} may have no value here. Some paths the borrow checker considers never assigned it.{runtime} The borrow checker {moved}, so {me} can't be used here")
}

/// A scope end of an array some elements' payloads of which were moved
/// out (`ScopeArray::empty_payload`): what each element still drops,
/// after `base` ("a goes out of scope.").
pub(crate) fn array_payload_scope_drop(mut title: String, parts: &crate::facts::schema::ScopeArray) -> String {
    for element in &parts.moved_payload {
        title.push_str(&format!(" The payload of {} was moved out.", styled_name_html(element)));
    }
    for (element, variant) in &parts.absent_variant {
        title.push_str(&format!(" {} holds {}.", styled_name_html(element), styled_name_html(variant)));
    }
    for element in &parts.empty_payload {
        title.push_str(&format!(" No payload remains to drop in {}.", styled_name_html(element)));
    }
    for element in &parts.left {
        title.push_str(&format!(" {} is dropped.", styled_name_html(element)));
    }
    for element in &parts.moved {
        title.push_str(&format!(" {} was moved out earlier.", styled_name_html(element)));
    }
    for element in &parts.conditional {
        title.push_str(&format!(" {} is dropped only on paths that still hold it.", styled_name_html(element)));
    }
    title
}

pub fn event_dot_partial_scope_drop(
    name: &String, split: &crate::facts::schema::PartialDrop, plain: bool, boxed: bool,
) -> String {
    if (plain || split.conditional.is_empty() || split.flag) && split.refilled.is_empty() && !split.one_of_two
        && split.payloads_moved.is_empty() && split.payloads_conditional.is_empty()
        && split.payloads_empty.is_empty() && !split.incomplete
    {
        return event_dot_struct_partial_go_out_of_scope(
            name, &split.moved, &split.conditional, &split.dropped, plain, true, true, boxed,
        );
    }
    let listed = |names: &[String]| join_and(&names.iter().map(|n| styled_name_html(n)).collect::<Vec<_>>());
    let conditional: Vec<_> = split.conditional.iter().filter(|n| !split.refilled.contains(n)).cloned().collect();
    let mut out = event_dot_struct_partial_go_out_of_scope(
        name, &split.moved, &conditional, &[], true, true, false, false,
    );
    for field in &split.refilled {
        let field = styled_name_html(field);
        out.push_str(&format!(" The original value of {field} is gone. A replacement is dropped here only on paths that assigned one."));
    }
    if split.one_of_two {
        out.push_str(&format!(" Exactly one of {} still has a value, so only that field is dropped here.", listed(&split.conditional)));
    }
    if !split.payloads_moved.is_empty() {
        let (values, verb) = if split.payloads_moved.len() == 1 { ("A value", "was") } else { ("Values", "were") };
        out.push_str(&format!(" {values} inside {} {verb} moved out earlier.", listed(&split.payloads_moved)));
    }
    if !split.payloads_conditional.is_empty() {
        let values = if split.payloads_conditional.len() == 1 { "A value" } else { "Values" };
        out.push_str(&format!(" {values} inside {} may have been moved out above.", listed(&split.payloads_conditional)));
    }
    if !split.payloads_empty.is_empty() {
        out.push_str(&format!(" No value inside {} remains to drop here.", listed(&split.payloads_empty)));
    }
    if !plain {
        if !split.dropped.is_empty() {
            let verb = if split.dropped.len() == 1 { "is" } else { "are" };
            out.push_str(&format!(" {} {verb} dropped.", listed(&split.dropped)));
        }
        if !split.one_of_two && !conditional.is_empty() {
            let fields = listed(&conditional);
            if conditional.len() == 1 {
                out.push_str(&format!(" {fields} is dropped here only on paths where it still holds a value."));
            } else {
                out.push_str(&format!(" Of {fields}, only the fields that still hold a value are dropped here."));
            }
        }
        if split.flag && (!split.conditional.is_empty() || !split.payloads_conditional.is_empty()) {
            out.push_str(" Rust uses drop flags to drop the values that are still there.");
        } else if split.incomplete && split.drops_resource {
            out.push_str(" Any remaining initialized fields that need dropping are dropped.");
        }
        if boxed {
            if !split.drops_resource || split.dropped.is_empty() && !split.incomplete
                && split.payloads_conditional.is_empty() && split.conditional.is_empty()
                && split.payloads_moved.iter().all(|name| split.payloads_empty.contains(name)) {
                out.push_str(" No field is dropped.");
            }
            out.push_str(" The Box's heap allocation, if it has one, is freed.");
        } else if !split.drops_resource {
            out.push_str(" No resource is dropped.");
        }
    }
    for drop in &split.variant_drops {
        use crate::facts::schema::VariantPayload;
        let column = styled_name_html(&drop.column);
        let variant_name = styled_name_html(&drop.variant);
        let variant = if &drop.column == name {
            variant_name.clone()
        } else {
            format!("{column}'s {variant_name} variant")
        };
        out.push_str(&match &drop.payload {
            VariantPayload::Empty => format!(" {variant} carries no payload."),
            VariantPayload::Copy(ty) => format!(" {variant} holds a value of type {} that needs no drop.", styled_name_html(ty)),
            VariantPayload::Moved(ty) => format!(" For {variant}, the {} payload was moved out.", styled_name_html(ty)),
            VariantPayload::Conditional(ty) if !drop.payload_flag => format!(
                " For {variant}, the {} payload is dropped if it is still present.", styled_name_html(ty)),
            VariantPayload::Conditional(ty) => format!(
                " For {variant}, a runtime drop flag tracks whether {column} still holds its {} payload.",
                styled_name_html(ty),
            ),
        });
        if drop.tracks_variant_init {
            out.push_str(" Rust tracks the move with a runtime drop flag.");
        }
    }
    out
}

pub fn state_maybe(name: &str, cause: Option<&str>) -> String {
    let me = styled_name_html(name);
    match cause {
        Some("imaginary") => format!("{me} still holds its value at runtime. The borrow checker considers a move on an unreachable path, so {me} can't be used here"),
        Some("moved") => format!("{me} may have been moved out, so it can't be used here"),
        Some("unassigned") => format!("{me} may have no value here because it hasn't been assigned on every path"),
        _ => format!("The borrow checker can't prove that {me} holds a value here"),
    }
}

/// A branch consumed the value but no compiler snapshot of the join is
/// available: the move is hedged, and the scope-end drop is too.
pub fn event_dot_branch_merge_maybe_moved_no_snapshot(name: &str, value: bool, note: &str) -> String {
    let mut text = state_maybe(name, Some("moved"));
    if !value {
        let me = styled_name_html(name);
        let (holds, rest) = split_drop_note(note);
        text.push_str(&format!(". If {me} still holds its resource{holds} when execution reaches the end of its scope, it is dropped{rest} there"));
    }
    text
}

pub fn state_imaginary_unassigned(name: &str) -> String {
    let me = styled_name_html(name);
    format!("{me} is assigned on every path that runs. The borrow checker also checks an unreachable path that skips the assignment, so {me} can't be used here")
}

pub fn event_dot_runtime_assigned(name: &str, resource: bool, mutable: bool, reassigned: Option<bool>, drop_note: &str) -> String {
    let name = styled_name_html(name);
    let until = if mutable { " until it's assigned again" } else { "" };
    let mut title = format!("{name} holds a value here on every path that runs. The borrow checker still considers paths that leave it without a usable value, so {name} can't be used here{until}.");
    if resource {
        let (holds, note) = split_drop_note(drop_note);
        title.push_str(&format!(" Its resource{holds} is dropped {}{note}.", drop_time(&name, reassigned)));
    }
    title
}

/// 2.x's "s's resource is being shared by one or more variables", and who
/// holds the borrow where the state table knows one holder.
pub fn state_shared_by(name: &String, holder: Option<&str>, value: bool) -> String {
    match holder {
        Some(h) => format!("{}. {} holds a shared borrow", state_partial_privilege(name, value), styled_name_html(h)),
        None => state_partial_privilege(name, value),
    }
}

/// RV3: a place several live shared loans restrict, each carried by one
/// named variable: "… r1 and r2 hold shared borrows" when each is its
/// loan's holder, else "… s stays borrowed while a and b are in use".
pub fn state_shared_by_several(name: &String, holders: &[String], exact: bool, value: bool) -> String {
    let names: Vec<Option<String>> = holders.iter().map(|h| Some(styled_name_html(h))).collect();
    if exact {
        format!("{}. {} hold shared borrows", state_partial_privilege(name, value), place_list(&names, "and"))
    } else {
        format!("{}. {} stays borrowed while {} are in use", state_partial_privilege(name, value), styled_name_html(name), place_list(&names, "and"))
    }
}

/// Names for a list of places; `None`: a temporary 2.x draws no column for.
pub(crate) fn place_list(names: &[Option<String>], conj: &str) -> String {
    let fmt: Vec<String> = names.iter().map(|n| n.clone().unwrap_or_else(|| "a temporary value".to_owned())).collect();
    match fmt.as_slice() {
        [init @ .., last] if !init.is_empty() => format!("{} {conj} {last}", init.join(", ")),
        _ => fmt.concat(),
    }
}

/// RustViz 3: a column some part of which is borrowed (`p.a`, `v[_]`):
/// the column can't be used as a whole meanwhile. `kind`: "shared",
/// "mutable", "reserved" (a two-phase `&mut` of a method call's receiver,
/// before the call) or "unique" (a closure's unique capture). `may`: on
/// some paths only.
pub fn state_lent_parts(name: &str, places: &[String], holder: Option<&str>, kind: &str, may: bool) -> String {
    let by = holder.map_or_else(String::new, |h| format!(" by {}", styled_name_html(h)));
    let (what, restricted) = match kind {
        "mutable" => ("mutable borrow", "used"),
        "unique" => ("unique borrow", "used"),
        "reserved" => ("reservation for a mutable borrow", "changed or moved"),
        _ => ("shared borrow", "changed or moved"),
    };
    let paths = if may { format!(" ({})", some_paths_why(false)) } else { String::new() };
    let me = styled_name_html(name);
    if places.len() == 1 {
        let place = &places[0];
        let is = if may { "may be" } else { "is" };
        let done = if kind == "reserved" { "reserved for a mutable borrow by a method call" } else { "borrowed" };
        format!("{place} {is} {done}{by} here{paths}. This {what} prevents {me} from being {restricted} as a whole until it ends")
    } else {
        let names = places.join(", ");
        let names = names.rsplit_once(", ").map_or(names.clone(), |(a, b)| format!("{a} and {b}"));
        format!("The borrow checker counts {what}s of {names} here{paths}. While they are in scope, {me} can't be {restricted} as a whole")
    }
}

/// sk1: whether two places are one, or one is a part of the other (`h.r`
/// and `h`, `v[_]` and `v`).
pub(crate) fn same_or_part(a: &str, b: &str) -> bool {
    let part = |x: &str, y: &str| x.strip_prefix(y).is_some_and(|rest| rest.starts_with(['.', '[']));
    a == b || part(a, b) || part(b, a)
}

/// sk1: whether `text` names `place` in code font, or a part or a whole of
/// it: a stroke that says "w stays borrowed while other.r is in use" has
/// named the holder `other`.
pub(crate) fn names_place(text: &str, place: &str) -> bool {
    let place = escape_tooltip_name(place);
    text.split(SPAN_BEGIN).skip(1).filter_map(|t| t.split(SPAN_END).next()).any(|n| same_or_part(n, &place))
}

/// sk1: a stroke's list of names, kept short: "a, b and c"; past three,
/// "a, b and 2 others".
pub(crate) fn short_list(names: &[String]) -> String {
    if names.len() > 3 {
        return format!("{}, {} and {} others", names[0], names[1], names.len() - 2);
    }
    place_list(&names.iter().cloned().map(Some).collect::<Vec<_>>(), "and")
}

/// sk1: what keeps `name` borrowed anywhere on a stroke that its other
/// clauses don't say, in D2's borrow-checker wording: "s stays borrowed
/// while r and t are in use", "… until `v.push` returns" for a call that
/// holds the loan, "… while `assert_eq!` uses it" for a macro (D21: a
/// macro doesn't return; `also`: after a clause naming another holder;
/// `some_paths`: the cells lend on some paths only).
pub fn state_stays_borrowed_while(name: &str, holders: &[String], calls: &[String], constructs: &[String], also: bool, some_paths: bool) -> String {
    let me = styled_name_html(name);
    let also = if also { "also " } else { "" };
    let mut how = Vec::new();
    if !holders.is_empty() {
        how.push(format!("while {} {} in use", short_list(holders), if holders.len() == 1 { "is" } else { "are" }));
    }
    let (macros, calls): (Vec<String>, Vec<String>) = calls.iter().cloned().partition(|c| c.ends_with(&format!("!{SPAN_END}")));
    if !calls.is_empty() {
        how.push(format!("until {} {}", short_list(&calls), if calls.len() == 1 { "returns" } else { "return" }));
    }
    if !macros.is_empty() {
        how.push(format!("while {} {} it", short_list(&macros), if macros.len() == 1 { "uses" } else { "use" }));
    }
    // (tr3: a `match`'s or `if let`'s scrutinee loan, D23.)
    if !constructs.is_empty() {
        how.push(format!("while {} {} it", short_list(constructs), if constructs.len() == 1 { "uses" } else { "use" }));
    }
    let text = format!("{me} {also}stays borrowed {}", how.join(" and "));
    if some_paths { format!("On some paths, {text}") } else { text }
}

/// sk1: the places a value keeps borrowed anywhere on a stroke that its
/// other clauses don't name, as the borrow checker counts them (G5: what
/// the value holds is not claimed).
pub fn state_value_keeps_borrowed(name: &str, lenders: &[String], also: bool) -> String {
    format!("The borrow checker {}keeps {} borrowed while {} is in use", if also { "also " } else { "" },
        short_list(lenders), styled_name_html(name))
}

/// RustViz 3: added to a borrowed column's title where the loan is held
/// by `holder` as the borrow checker counts it, but the facts can't say the
/// holder points to it (`result` of `longest(a, b)` may point into either).
pub fn state_kept_borrowed_by(name: &str, holder: &str) -> String {
    format!(". {} stays borrowed while {} is in use", styled_name_html(name), styled_name_html(holder))
}

/// RustViz 3: a column a `for` loop's iterator borrows, where 2.x had no
/// loop title: 2.x's clause and who holds the borrow.
pub fn state_borrowed_by_loop_iterator_holder(name: &String, holds_value: bool, mutable: bool) -> String {
    let me = styled_name_html(name);
    if mutable {
        format!("{me}'s {} is mutably borrowed by the `for` loop's iterator. While the iterator or a reference it yielded keeps the borrow live, {me} can't be used", held(holds_value))
    } else {
        format!("{}. The `for` loop's iterator holds a shared borrow", state_partial_privilege(name, holds_value))
    }
}

pub fn state_through(reference: &str) -> String {
    format!(". This borrow was taken through {}", styled_name_html(reference))
}

pub fn state_unnamed_part(name: &str, maybe: bool) -> String {
    let me = styled_name_html(name);
    let moved = if maybe { "may have been" } else { "was" };
    format!("Part of {me} {moved} moved out, so {me} can't be used as a whole")
}

/// Why a column is borrowed on some paths only (the state table's
/// `may_lend`): a branch above took the borrow on some paths, or (each path
/// took it but) on some the variable holding it was given another value.
fn some_paths_why(overwritten: bool) -> &'static str {
    if overwritten {
        "on some paths, what held the borrow was given another value"
    } else {
        "a branch above borrowed it on some paths only"
    }
}

/// RustViz 3: a column immutably borrowed on some paths only: the borrow
/// checker treats it as borrowed on every path.
pub fn state_maybe_shared(name: &str, holder: Option<&str>, value: bool, read_only: bool, overwritten: bool) -> String {
    let me = styled_name_html(name);
    let by = holder.map_or(String::new(), |h| format!(" by {}", styled_name_html(h)));
    let restriction = if read_only { "is read-only" } else { "can't be changed or moved as a whole" };
    format!("{me}'s {} may be immutably borrowed{by} here ({}), so {me} {restriction} until that borrow ends", held(value), some_paths_why(overwritten))
}

/// RustViz 3: `state_maybe_lent_out` for a borrow that is a closure's
/// unique capture on some paths.
pub fn state_maybe_exclusive(name: &str, overwritten: bool) -> String {
    let me = styled_name_html(name);
    format!("{me} may be exclusively borrowed here ({}), so {me} can't be used until that borrow ends", some_paths_why(overwritten))
}

pub fn state_imaginary_ref(name: &String, mutable: bool, shared: bool, may: bool) -> String {
    let me = styled_name_html(name);
    let holds = ref_line_holds_reference(&me, mutable);
    if shared && mutable {
        let loan = if may { "may restrict" } else { "restricts" };
        format!("{holds}. {me} can read the borrowed value. A shared borrow {loan} access through {me}, so the borrow checker won't allow writes through it here")
    } else {
        format!("{holds}. A borrow restricts access through {me} here")
    }
}

pub fn state_moved_out(name: &str, holds_value: bool) -> String {
    format!("{}'s {} was moved out, so it can't be used here", styled_name_html(name), held(holds_value))
}

/// RustViz 3: a value that borrows (an iterator, a `Vec<&str>`, an
/// `Option<&T>`), not a reference itself, with the places whose loans the
/// borrow checker counts in it here.
pub fn state_holder_borrows_from(name: &str, sources: &[Option<String>], value: bool) -> String {
    let me = styled_name_html(name);
    format!("{me} holds a {} that borrows from {} ({me} isn't a reference itself)", held(value), place_list(sources, "and"))
}

/// The borrow checker can count loans through a value such as an empty Option.
pub fn state_value_holds_loans(name: &String, copy: bool, lenders: &[Option<String>], temporary: bool, value: bool) -> String {
    let mut title = state_holder_starts_empty(name, value);
    if copy {
        title.push_str(". ");
        title.push_str(&state_full_privilege_copyable(name));
    }
    if !lenders.is_empty() {
        let me = styled_name_html(name);
        let places = place_list(lenders, "and");
        title.push_str(&format!(". The borrow checker keeps {places} borrowed while {me} is in use"));
    }
    if temporary {
        title.push_str(". It can hold a reference that borrows from a temporary");
    }
    title
}

/// RustViz 3: added to the title of a value that holds references: the
/// places whose loans its origins contain here.
pub fn state_holder_tracks(name: &str, sources: &[Option<String>]) -> String {
    // (No lender, a constant's only: nothing to say.)
    if sources.is_empty() { return String::new(); }
    format!(". The borrow checker tracks borrowed data from {} through {}", place_list(sources, "and"), styled_name_html(name))
}

pub fn state_imaginary_borrow(name: &str, exclusive: bool) -> String {
    let n = styled_name_html(name);
    let mut text = format!(
        "The borrow checker treats {n} as {}borrowed here, even though the alternative that takes the borrow never runs",
        if exclusive { "exclusively " } else { "immutably " }
    );
    // (t5b, single renderer: and what that leaves the place able to do, as
    // the borrow checker sees it, E0499/E0502 on a use there.)
    if crate::svg_generator::svg_frontend::timeline_panel::single::enabled() {
        text.push_str(&format!(", so {n} {}", if exclusive { "can't be used here" } else { "is read-only here" }));
    }
    text
}

/// RustViz 3: added to the title of a column borrowed on some paths only:
/// every place whose loans the holder's origins contain here (some may be
/// held on every path, others on some).
pub fn state_loan_sources(holder: &str, sources: &[Option<String>]) -> String {
    state_holder_tracks(holder, sources)
}

pub fn state_parts_imaginary(name: &String, parts: &crate::facts::schema::Parts, imaginary: &[String]) -> String {
    let mut title = if parts.moved.is_empty() && parts.maybe.is_empty() {
        format!("{} can't be used as a whole", styled_name_html(name))
    } else {
        state_table_partly_moved(name, &parts.moved, &parts.maybe, &[], false)
    };
    for field in imaginary {
        title.push_str(". ");
        title.push_str(&state_maybe(field, Some("imaginary")));
    }
    title
}

// RustViz 3: the line of a Box whose contents were moved out (`let s =
// *b;`, or every field of its payload): the Box itself wasn't moved and
// still owns its heap allocation, freed when it is dropped, but it can't
// be used as a whole (E0382) until it gets new contents. `maybe`: on some
// paths only.
pub fn state_box_contents_moved(my_name: &String, maybe: bool) -> String {
    let me = styled_name_html(my_name);
    format!(
        "{0}'s contents {1} moved out, so {0} can't be used as a whole; the Box itself wasn't moved: its heap allocation, if it has one, is freed when {0} is dropped",
        me, if maybe { "may have been" } else { "were" }
    )
}

// mf7: `state_box_contents_moved` for a Box every field of whose payload
// was moved out, part by part (`drop(b.0); drop(b.1);`): which parts.
pub fn state_box_parts_moved(my_name: &String, parts: &[String]) -> String {
    let fmt: Vec<String> = parts.iter().map(|m| styled_name_html(m)).collect();
    let list = match fmt.as_slice() {
        [init @ .., last] if !init.is_empty() => format!("{} and {}", init.join(", "), last),
        _ => fmt.concat(),
    };
    let me = styled_name_html(my_name);
    format!("{me}'s contents were moved out ({list}), so {me} can't be used as a whole; the Box itself wasn't moved: its heap allocation, if it has one, is freed when {me} is dropped")
}

// RustViz 3: the line of a Box every field of whose payload was moved out,
// some of them on some paths only (`surely` / `maybe`): it can't be used as
// a whole (E0382), and it still owns its heap allocation.
pub fn state_box_fields_maybe_gone(my_name: &String, surely: &[String], maybe: &[String]) -> String {
    fn list(names: &[String]) -> String {
        let fmt: Vec<String> = names.iter().map(|m| styled_name_html(m)).collect();
        match fmt.as_slice() {
            [init @ .., last] if !init.is_empty() => format!("{} and {}", init.join(", "), last),
            _ => fmt.concat(),
        }
    }
    let moved = match surely.len() {
        0 => format!("{} may have been moved out", list(maybe)),
        n => format!("{} {} moved out and {} may have been", list(surely), if n > 1 { "were" } else { "was" }, list(maybe)),
    };
    format!(
        "{0} {2} partially moved: {1}, so {0} can't be used as a whole; the Box itself wasn't moved: its heap allocation, if it has one, is freed when {0} is dropped",
        styled_name_html(my_name), moved, if surely.is_empty() { "may be" } else { "is" }
    )
}

// RustViz 3: the line of a struct some of whose fields were moved out, as
// the state table (MIR) knows it: `surely` moved out on every path,
// `maybe` on some, and `partly` fields with a part of them moved out that
// has no name of its own (an array element). It can't be used as a whole
// (E0382). `others_usable`: the facts show every other field whole and
// usable on every path (not lent `&mut`), so it says they still can be
// used; otherwise nothing is said about them.
pub fn state_table_partly_moved(my_name: &String, surely: &[String], maybe: &[String], partly: &[String], others_usable: bool) -> String {
    state_table_partly_moved_hedged(my_name, surely, maybe, partly, &[], others_usable)
}

/// `state_table_partly_moved` with `partly_maybe`: fields a part of which
/// with no name (an enum payload) may have been moved out, on some paths
/// only.
pub fn state_table_partly_moved_hedged(my_name: &String, surely: &[String], maybe: &[String], partly: &[String], partly_maybe: &[String], others_usable: bool) -> String {
    fn list(names: &[String]) -> String {
        let fmt: Vec<String> = names.iter().map(|m| styled_name_html(m)).collect();
        match fmt.as_slice() {
            [init @ .., last] if !init.is_empty() => format!("{} and {}", init.join(", "), last),
            _ => fmt.concat(),
        }
    }
    let mut clauses = Vec::new();
    if !surely.is_empty() {
        clauses.push(format!("{} {} moved out", list(surely), if surely.len() > 1 { "were" } else { "was" }));
    }
    if !maybe.is_empty() {
        clauses.push(format!("{} may have been moved out", list(maybe)));
    }
    if !partly.is_empty() {
        clauses.push(if partly.len() > 1 {
            format!("parts of {} were moved out", list(partly))
        } else {
            format!("part of {} was moved out", list(partly))
        });
    }
    if !partly_maybe.is_empty() {
        clauses.push(if partly_maybe.len() > 1 {
            format!("parts of {} may have been moved out", list(partly_maybe))
        } else {
            format!("part of {} may have been moved out", list(partly_maybe))
        });
    }
    let said = match clauses.as_slice() {
        [init @ .., last] if !init.is_empty() => format!("{} and {}", init.join(", "), last),
        _ => clauses.concat(),
    };
    format!(
        "{0} {3} partially moved: {1}, so {0} can't be used as a whole{2}",
        styled_name_html(my_name), said, if others_usable { "; its other fields still can" } else { "" },
        if surely.is_empty() && partly.is_empty() { "may be" } else { "is" }
    )
}

// RustViz 3: the line of a struct every field of which was moved out,
// some of them on some paths only (`surely` / `maybe`): neither it nor any
// field of it can be used (E0382). What happens to what may be left
// depends on what follows (a new value, its scope end), so it isn't said.
pub fn state_table_fields_maybe_gone(my_name: &String, surely: &[String], maybe: &[String]) -> String {
    fn list(names: &[String]) -> String {
        let fmt: Vec<String> = names.iter().map(|m| styled_name_html(m)).collect();
        match fmt.as_slice() {
            [init @ .., last] if !init.is_empty() => format!("{} and {}", init.join(", "), last),
            _ => fmt.concat(),
        }
    }
    let moved = match surely.len() {
        0 => format!("{} may have been moved out", list(maybe)),
        n => format!("{} {} moved out and {} may have been", list(surely), if n > 1 { "were" } else { "was" }, list(maybe)),
    };
    format!(
        "{0} {2} partially moved: {1}, so {0} can't be used as a whole, nor can any of its fields",
        styled_name_html(my_name), moved, if surely.is_empty() { "may be" } else { "is" }
    )
}

// The line of a struct every field of which was moved out (`let Pair { a,
// b } = p;`) where it is drawn on: rustc calls it partially moved (the
// struct's own place was never moved), but nothing of it can be used, and
// nothing is left in it to drop.
pub fn state_fields_all_moved(my_name: &String, moved: &[String]) -> String {
    let names: Vec<String> = moved.iter().map(|m| styled_name_html(m)).collect();
    let list = match names.as_slice() {
        [init @ .., last] if !init.is_empty() => format!("{} and {}", init.join(", "), last),
        _ => names.concat(),
    };
    format!(
        "{0} is partially moved: {1} {2} moved out, so neither {0} nor any of its fields can be used; nothing is left in {0} to drop",
        styled_name_html(my_name), list, if names.len() > 1 { "were" } else { "was" }
    )
}

// The line of an array a slice pattern moved some elements out of
// (`[c, _] => …`, #1285): the elements `left` stay in it, and are dropped
// at its scope end, but it can't be used as a whole any more. `maybe`:
// moved on some paths through a conditional above only.
pub fn state_elems_moved(my_name: &String, moved: &[String], left: &[String], maybe: bool) -> String {
    fn list(names: &[String]) -> String {
        let fmt: Vec<String> = names.iter().map(|m| styled_name_html(m)).collect();
        match fmt.as_slice() {
            [init @ .., last] if !init.is_empty() => format!("{} and {}", init.join(", "), last),
            _ => fmt.concat(),
        }
    }
    let verb = match (moved.len() > 1, maybe) {
        (_, true) => "may have been",
        (true, false) => "were",
        (false, false) => "was",
    };
    let rest = if left.is_empty() {
        String::new()
    } else {
        format!("; {} {} still in it", list(left), if left.len() > 1 { "are" } else { "is" })
    };
    format!(
        "{0} is partially moved: {1} {2} moved out, so {0} can't be used as a whole{3}",
        styled_name_html(my_name), list(moved), verb, rest
    )
}

pub fn state_full_privilege_value(my_name: &String) -> String {
    format!("{0} holds a value", styled_name_html(my_name))
}

pub fn state_full_privilege_copyable(my_name: &String) -> String {
    let my_name_fmt = styled_name_html(my_name);

    format!(
        "{0} holds a copyable value",
        my_name_fmt
    )
}

// FullPrivilege on a reference's lifeline. A reference never owns
// the resource it points to, so the owner wording above would be
// false; describe what the reference permits instead. `pointee_copy`:
// the referent type is Copy (`&mut i32`), so it's "the borrowed
// value", matching the lender's own column (#312).
pub fn state_mut_ref_full_privilege(my_name: &String, pointee_copy: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    format!(
        "{0} holds a mutable reference; it can read and write the borrowed {1}",
        my_name_fmt, held(pointee_copy)
    )
}

pub fn state_static_ref_full_privilege(my_name: &String, pointee_copy: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    format!(
        "{0} holds an immutable reference; it can read the borrowed {1}",
        my_name_fmt, held(pointee_copy)
    )
}

// Closure binding's FullPrivilege state. Two flavours so the
// timeline tooltip distinguishes a `move ||` (closure owns the
// captured resources — drop runs at scope-end) from a borrow-only
// closure (captures a reference; nothing of the resource is owned
// by the closure value itself). The move-flavoured variant takes
// the count of move-captured upvars so the tooltip is honest
// about whether the closure owns one or many resources.
pub fn state_closure_full_privilege_with_resource(my_name: &String, move_capture_count: usize) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let noun = if move_capture_count == 1 { "resource" } else { "resources" };
    format!(
        "{0} owns a closure which owns {1} {2} via capture",
        my_name_fmt, move_capture_count, noun
    )
}

// A non-reference variable whose value holds a borrow (`let it =
// v.iter();`, `let third = v.get(2);`; #336). It owns that value (an
// iterator, an Option), but not the data the value borrows, so the
// generic "is the owner of the resource" is avoided.
pub fn state_holder_full_privilege(my_name: &String, value: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    format!(
        "{0} holds a {1} that contains a reference ({0} isn't a reference itself)",
        my_name_fmt, held(value)
    )
}

// A holder whose value starts out without a reference (`let mut refs
// = Vec::new();`, filled later by `refs.push(&s)`; #392). Its type can
// hold references; whether it holds one depends on the line.
pub fn state_holder_starts_empty(my_name: &String, value: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    format!(
        "{0} owns a {1} that can hold references ({0} isn't a reference itself)",
        my_name_fmt, held(value)
    )
}

/// What the value of a holder (`it` in `let it = v.iter();`) borrows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HolderLender {
    /// The data a reference points to (`v: &Vec<i32>`; #393).
    Pointee,
    /// A field reached through a reference (`self.items`; #1080).
    FieldThroughRef,
    /// A variable's own resource or value.
    Own,
}

/// A shared reference can keep several input loans live, including an
/// exclusive loan that the stored reference itself cannot write through.
pub(crate) fn stored_loan_message(detail: crate::event_order::StoredLoan, holder: &ResourceTy, lender: &ResourceTy,
    method: Option<&str>, ended: bool, projected: Option<&str>) -> String {
    use crate::event_order::StoredLoan;
    let h = styled_name_html(&holder.name());
    let l = styled_name_html(&lender.name());
    match detail {
        StoredLoan::SharedInput { mutable, binding } | StoredLoan::Carrier { mutable, binding } => {
            let kind = if mutable { "mutable" } else { "shared" };
            let place = if let Some(place) = projected {
                place.to_owned()
            } else if binding && lender.extract_rap().is_some_and(|r| r.is_member()) {
                format!("the reference-valued field {l}")
            } else if binding {
                format!("the binding {l}")
            } else if lender.is_ref() {
                format!("the referent of {l}")
            } else {
                l
            };
            if ended {
                return format!("The shared reference in {h} stops keeping the {kind} borrow of {place} live");
            }
            if matches!(detail, StoredLoan::Carrier { .. }) {
                let when = method.map_or_else(String::new, |f| format!("After {}, ", styled_name_html(f)));
                let noun = held(crate::svg_generator::data::holds_copy_value(holder));
                return format!("{when}{h} holds a {noun} that can contain references ({h} isn't a reference itself). The borrow checker keeps the {kind} borrow of {place} live while {h} is in use");
            }
            let start = match method {
                Some(f) => format!("{} stores a shared reference in {h}", styled_name_html(f)),
                None => format!("{h} holds a shared reference"),
            };
            format!("{start} ({h} isn't a reference itself). While that reference is in use, the borrow checker keeps the {kind} borrow of {place} live")
        }
        StoredLoan::UniqueCapture if ended => format!("The stored closure's unique immutable borrow of {l} ends"),
        StoredLoan::UniqueCapture => {
            let start = method.map_or_else(|| format!("{h} holds a closure"), |f| format!("{} stores a closure in {h}", styled_name_html(f)));
            format!("{start} with a unique immutable capture of {l}. The closure can write through {l}, and other code cannot use {l} while the capture is live")
        }
    }
}

// The holder's dot where its value starts borrowing `from`. When
// `from` is itself a reference (a reference parameter `v: &Vec<i32>`
// in `let it = v.iter();`; #393), the value borrows the data `from`
// points to, not the reference. A lender with nothing to drop (an
// `i32`) holds a "value", not a "resource" (#484).
// A field reached through a reference (`self.items` in `let it =
// self.items.iter();` with `self: &mut Self`; #1080) is named as the
// place it is.
pub fn event_dot_holder_borrow(my_name: &String, from_name: &String, is_mut: bool, from: HolderLender, holds_value: bool, option_ref: bool, holder_value: bool) -> String {
    let what = match from {
        HolderLender::Pointee => format!("the data {} points to", styled_name_html(from_name)),
        HolderLender::FieldThroughRef => styled_name_html(from_name),
        HolderLender::Own => format!("{}'s {}", styled_name_html(from_name), if holds_value { "value" } else { "resource" }),
    };
    format!(
        "{0} holds a {5} that {3}{1} {4} {2} ({0} isn't a reference itself)",
        styled_name_html(my_name),
        if is_mut { "mutably" } else { "immutably" },
        what,
        if option_ref { "can " } else { "" },
        if option_ref { "borrow" } else { "borrows" },
        held(holder_value),
    )
}

// `let k = Box::new(r);` with r a `&mut` parameter (#1289): k's value
// holds the reference r held, which borrows the caller's data (no
// column in this fn).
pub fn event_dot_holder_borrow_caller(my_name: &String) -> String {
    format!(
        "{0}'s value holds the reference moved into it, so {0} mutably borrows the caller's data ({0} isn't a reference itself)",
        styled_name_html(my_name)
    )
}

// `let it2 = it;` where `it` holds a borrow: it2 takes over the value
// and, with it, the borrow.
pub fn event_dot_holder_acquire(my_name: &String, from_name: &String) -> String {
    format!(
        "{0} takes over {1}'s value, and the borrow it holds",
        styled_name_html(my_name), styled_name_html(from_name)
    )
}

pub fn event_dot_replaced_callable(name: &str, source: &str) -> String {
    format!("{} takes over {}'s value. Any borrows that value holds move with it", styled_name_html(name), styled_name_html(source))
}

// `let o = Some(r);`, `let v = vec![r];` with r a `&mut` (#1128): the
// reference r held is moved into o's value, so o now holds the borrow.
pub fn event_dot_holder_takes_ref(my_name: &String, from_name: &String) -> String {
    format!(
        "the reference {1} held is moved into {0}'s value, so {0} now holds its borrow",
        styled_name_html(my_name), styled_name_html(from_name)
    )
}

// `let h = g;` with g a closure (#704): h gets g's closure value, a
// copy (a closure that captures by reference only shared borrows, and
// otherwise Copy values, is Copy) or by a move. Nothing is captured.
// The borrows g's captures made go with the value: a copy holds them
// too, a moved-to h holds them instead of g.
// `assigned`: `h = g;` over a value h had (only for a copy).
pub fn event_dot_closure_value_acquire(my_name: &String, from_name: &String, is_copy: bool, borrows: usize, assigned: bool) -> String {
    let (h, g) = (styled_name_html(my_name), styled_name_html(from_name));
    let s = if borrows == 1 { "" } else { "s" };
    let copy = if assigned { "is assigned a copy of" } else { "is initialized with a copy of" };
    match (is_copy, borrows) {
        (true, 0) => format!("{0} {2} {1}", h, g, copy),
        (true, _) => format!("{0} {3} {1}, and holds the same borrow{2} as {1}", h, g, s, copy),
        (false, 0) => format!("{0} takes over {1}'s value", h, g),
        (false, _) => format!("{0} takes over {1}'s value, and the borrow{2} it holds", h, g, s),
    }
}

// Scope end of a holder that still holds its value and needs drop (a
// `Vec<&T>`, a `Box<dyn Fn() + '_>`): its resource is dropped (#484). A
// holder with nothing to drop (an `Iter`) never gets this suffix: its
// scope end claims no drop.
pub fn event_dot_holder_drop_suffix() -> String {
    ". Its resource is dropped, but not the data it borrowed.".to_owned()
}

pub fn state_closure_full_privilege_no_resource(my_name: &String) -> String {
    let my_name_fmt = styled_name_html(my_name);
    format!("{0} owns a closure", my_name_fmt)
}

// More than one ResourceOwner has access to the underlying resource
// This means that it is not possible to create a mutable reference
// on the next line.
// About borrow_count: this value is at least one at any time.
//      When the first static reference of this ResourceOwner is created,
//          this value is set to 1;
//      When a new static reference is borrowed from this variable, increment by 1;
//      When a static reference goes out of scope, decrement this value by 1;
//      When a decrement happens while the borrow_count is 1, the state becomes
//          FullPrivilege once again.
// The lender's dot of a borrow of all of `whole` by a pattern binding
// that points to its part `part` (`let (a, b) = &mut t;`, #1130): one
// loan of t, which a and b each reach a different part of.
pub fn event_dot_lend_part(whole: &str, part: &str, to: &str, mutable: bool) -> String {
    let (w, p, t) = (styled_name_html(whole), styled_name_html(part), styled_name_html(to));
    if mutable {
        format!("{1} is mutably borrowed by {2}, as part of a mutable borrow of all of {0}; {0} can't be used while the borrow is live", w, p, t)
    } else {
        format!("{1} is immutably borrowed by {2}, as part of an immutable borrow of all of {0}; {0} is read-only while the borrow is live", w, p, t)
    }
}

// A field's segment while the struct it is in is borrowed as a whole
// (`let r = &mut p;`, `let (a, b) = &mut t;`; #1130, #1193): the field is
// borrowed with it. `by`: the one holder of the borrow, if known.
pub fn state_lent_with_parent(my_name: &str, parent: &str, by: Option<&str>, mutable: bool, read_only: bool) -> String {
    let me = styled_name_html(my_name);
    let by = by.map_or(String::new(), |b| format!(" by {}", styled_name_html(b)));
    if mutable {
        format!("{0} is mutably borrowed along with {1}{2}; {0} can't be used until the borrow ends", me, styled_name_html(parent), by)
    } else {
        let restriction = if read_only { "is read-only" } else { "can't be changed or moved as a whole" };
        format!("{me} is immutably borrowed along with {}{by}; {me} {restriction} while the borrow is live", styled_name_html(parent))
    }
}

/// RustViz 3 (P1-3b): the one live loan of a part of an owner, as the
/// owner's title says it: "p.a is mutably borrowed by r" (`holder`: a
/// variable the facts prove took this loan and holds nothing else).
pub fn part_loan(place: &str, kind: &str, holder: Option<&str>) -> String {
    let by = holder.map_or_else(String::new, |h| format!(" by {}", styled_name_html(h)));
    format!("{} is {}{by}", place, part_loan_kind(kind))
}

/// RustViz 3 (P1-3b): the one loan of a part, taken on some paths only;
/// the borrow checker counts it on every path.
pub fn part_loan_maybe(place: &str, kind: &str, holder: Option<&str>) -> String {
    let while_ = holder.map_or_else(String::new, |h| format!(" while {} is in use", styled_name_html(h)));
    format!("{} may be {}; the borrow checker counts it as borrowed{while_}", place, part_loan_kind(kind))
}

/// RustViz 3 (P1-3b): live loans of parts of an owner as the borrow
/// checker counts them (`groups`: the places by kind, strongest first).
/// They need not all be taken on one path (an or-pattern's `t.0` and
/// `t.1`), nor be what `holder` points to now (`r = &other` on some path):
/// `holder` is only the variable whose use keeps them live.
pub fn part_loans_counted(groups: &[(&str, Vec<String>)], holder: Option<&str>) -> String {
    let each: Vec<String> = groups.iter().map(|(kind, places)| {
        let names = match places.as_slice() {
            [init @ .., last] if !init.is_empty() => format!("{} and {last}", init.join(", ")),
            _ => places.concat(),
        };
        format!("{names} as {}", part_loan_kind(kind))
    }).collect();
    let while_ = holder.map_or_else(String::new, |h| format!(" while {} is in use", styled_name_html(h)));
    format!("the borrow checker counts {}{while_}", each.join(" and "))
}

/// A lent part's name: a place (styled), or a phrase ("what the reference
/// in s.v points to", "a part of s") with the places in it styled.
pub(crate) fn part_name_html(place: &str) -> String {
    if let Some(r) = place.strip_prefix("what the reference in ").and_then(|r| r.strip_suffix(" points to")) {
        format!("what the reference in {} points to", styled_name_html(r))
    } else if let Some(c) = place.strip_prefix("a part of ") {
        format!("a part of {}", styled_name_html(c))
    } else {
        styled_name_html(place)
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

fn part_loan_kind(kind: &str) -> &'static str {
    match kind {
        "mut" => "mutably borrowed",
        "unique" => "uniquely borrowed",
        // (A two-phase borrow: a method's receiver, a free function's
        // `&mut` argument, an overloaded `+=`'s left side.)
        "reserved" => "reserved for a mutable borrow",
        _ => "immutably borrowed",
    }
}

/// RustViz 3 (P1-3b): an owner's title while a part of it is lent: its
/// own clause (`teaching`: "p is the owner of the resource", or what was
/// moved out of it), the loans, and what the borrow checker
/// then forbids of the owner as a whole (`reason`: `part_loan` or
/// `part_loans_counted`). `exclusive`: a mutable or unique
/// loan; else a shared one or a reservation. `behind_ref`: every such loan
/// is of a place behind a reference the owner holds (`*s.p`): giving the
/// owner a new value doesn't touch it, so `s = ..` is still allowed (and so
/// is reading `s`, for a shared loan). `moved`: part of the owner was moved
/// out, which `teaching` says already keeps it from being used as a whole.
pub fn state_part_lent(teaching: &str, owner: &str, reason: &str, exclusive: bool, behind_ref: bool, moved: bool) -> String {
    let me = styled_name_html(owner);
    if moved {
        return format!("{teaching}. {}{}", reason[..1].to_uppercase(), &reason[1..]);
    }
    let restriction = match (exclusive, behind_ref) {
        (true, false) => "use",
        (true, true) => "read, borrow or move",
        (false, false) => "change or move",
        (false, true) => "move or mutably borrow",
    };
    format!("{teaching}; {reason}, so you can't {restriction} {me} as a whole")
}

pub fn state_partial_privilege(my_name: &String, holds_value: bool) -> String {
    // update styling
    let my_name_fmt = styled_name_html(my_name);
    
    format!(
        "{0}'s {1} is being shared by one or more variables",
        my_name_fmt, held(holds_value)
    )
}

// The dot where a `for` loop's iterator borrows a variable whose loop
// variables don't (`for &y in &v`, `for _ in &mut v`; #885).
pub fn event_dot_lend_to_loop_iterator(my_name: &String, is_mut: bool, holds_value: bool) -> String {
    if is_mut {
        format!(
            "{0}'s {1} is mutably borrowed by the `for` loop's iterator; {0} can't be used until the loop ends",
            styled_name_html(my_name), held(holds_value)
        )
    } else {
        state_borrowed_by_loop_iterator(my_name, holds_value)
    }
}

/// The holder named, in `event_dot_reacquire_still_borrowed`, for a
/// borrow only a `for` loop's iterator holds (#900). Not a variable, so
/// not styled as one.
pub const LOOP_ITERATOR_HOLDER: &str = "the `for` loop's iterator";

/// Who holds the `&mut` borrow a column is lent out to, for
/// `state_lent_out`.
pub enum LentTo<'a> {
    /// A variable (or field) holding the reference.
    Var(&'a str),
    /// A closure that captured it mutably.
    Closure(&'a str),
    /// A `for` loop's iterator, which has no column.
    LoopIterator,
    /// Nothing RustViz can name (several holders, or a call's result
    /// that isn't bound).
    Unknown,
    /// RV3: a call the loan was passed to, or the closure passed to one,
    /// already worded ("sort_by_key", "the closure passed to sort_by_key").
    Phrase(&'a str),
}

/// RustViz 3: a column a closure borrows uniquely (it writes through a
/// `&mut` reference stored in it: `*h.r += 1`), which is neither a shared
/// nor a mutable borrow of the column: nothing else can use it until the
/// borrow ends, but the closure doesn't change it, only what it points to.
pub fn state_unique_lent(my_name: &String, to: LentTo) -> String {
    let me = styled_name_html(my_name);
    let by = match &to {
        LentTo::Var(v) | LentTo::Closure(v) => format!(" by closure {}", styled_name_html(v)),
        LentTo::Phrase(p) if p.starts_with("the closure ") => format!(" by {p}"),
        _ => " by a closure".to_owned(),
    };
    format!(
        "{0} is uniquely borrowed{1}, which writes through a reference stored in {0} (not to {0} itself); {0} can't be used until the borrow ends",
        me, by
    )
}

/// RustViz 3: a column mutably borrowed on some paths only (the borrow was
/// taken in one arm of a branch): the borrow checker treats it as borrowed
/// on every path, so it can't be used until that borrow ends.
pub fn state_maybe_lent_out(my_name: &String, overwritten: bool) -> String {
    let me = styled_name_html(my_name);
    format!("{0} may be mutably borrowed here ({1}), so {0} can't be used until that borrow ends", me, some_paths_why(overwritten))
}

/// RustViz 3: a column reserved for a two-phase mutable borrow (a method
/// call's `&mut self` receiver, `v.push(v.len())`, while the call's
/// arguments run): it can still be read, not changed or moved, until the
/// call starts and the mutable borrow begins. `call`: the method's name.
pub fn state_reserved(my_name: &String, call: Option<&str>) -> String {
    let me = styled_name_html(my_name);
    let by = call.map_or(" by a method call".to_owned(), |c| format!(" by the call to {}", styled_name_html(&c.to_owned())));
    format!("{0} is reserved for a mutable borrow{1}: until that call starts, {0} can still be read, but not changed or moved", me, by)
}

/// A two-phase reservation on a reference column. Reserving the referent
/// still allows shared access through the reference and can allow replacing
/// the binding. A reservation on the binding itself restricts that too.
pub fn state_ref_reserved(name: &str, mutable: bool, call: Option<&str>, binding_reserved: bool, binding_shared: bool) -> String {
    let me = styled_name_html(name);
    let kind = if mutable { "mutable" } else { "shared" };
    // An aggregate can also reserve a reborrow while evaluating its operands.
    let (by, until) = call.map_or_else(|| (String::new(), "Until activation"),
        |c| (format!(" by the call to {}", styled_name_html(c)), "Until the call starts"));
    let mut title = format!("{me} holds a {kind} reference. ");
    if binding_reserved {
        title.push_str(&format!("The reference {me} is reserved for a mutable borrow{by}. {until}, shared reads of {me} are allowed. The reservation blocks moving, replacing, or mutably borrowing the reserved reference"));
    } else {
        title.push_str(&format!("Access through {me} is reserved for a mutable borrow{by}. {until}, shared reads through {me} are allowed. The reservation blocks moving the reference or taking another mutable borrow of the reserved place"));
    }
    if binding_shared {
        title.push_str(&format!(". The binding {me} is also shared and cannot be replaced while that shared borrow is live"));
    }
    title
}

pub fn state_repointed_lender(name: &str, holder: &str, value: bool) -> String {
    let me = styled_name_html(name);
    let holder = styled_name_html(holder);
    format!("On paths where {holder} still points to {me}, {me}'s {} is mutably borrowed by {holder}. The borrow checker restricts access to {me} until the borrow ends", held(value))
}

/// What the exclusive loan on this segment restricts.
pub enum LentPlace {
    Owned { holds_value: bool },
    RefBinding,
    ThroughRef { pointee_copy: bool, binding_borrowed: bool },
}

/// A revoked-privilege segment. The source can be conditional even
/// though borrowck restricts access on every path after the join.
pub fn state_lent_out(name: &str, to: LentTo, place: LentPlace, alt: Option<&crate::svg_generator::data::BreakAlt>) -> String {
    let me = styled_name_html(name);
    let by = match &to {
        LentTo::Var(v) => format!(" by {}", styled_name_html(v)),
        LentTo::Closure(c) => format!(" by closure {}", styled_name_html(c)),
        LentTo::LoopIterator => " by the `for` loop's iterator".to_owned(),
        LentTo::Phrase(p) => format!(" by {p}"),
        LentTo::Unknown => String::new(),
    };
    let condition = alt.map_or_else(String::new, break_alt_if_suffix);
    let subject = match place {
        LentPlace::ThroughRef { pointee_copy, binding_borrowed } => {
            let pointee = held(pointee_copy);
            let while_live = if matches!(to, LentTo::LoopIterator) {
                "While the iterator or a reference it yielded keeps the borrow live"
            } else {
                "Until the borrow ends"
            };
            let reassign = if binding_borrowed {
                format!("The binding {me} is also borrowed, so it cannot be assigned a new reference yet")
            } else {
                "A mutable binding can still be assigned a new reference if the binding itself is unborrowed".to_owned()
            };
            return format!("the {pointee} {me} points to is mutably borrowed{by} through {me}{condition}. {while_live}, the reference in {me} can't be read, moved, or used to access the {pointee}. {reassign}");
        }
        LentPlace::RefBinding => format!("{me} is mutably borrowed{by}"),
        LentPlace::Owned { holds_value } => format!("{me}'s {} is mutably borrowed{by}", held(holds_value)),
    };
    let until = if matches!(to, LentTo::LoopIterator) { "the loop ends" } else { "the borrow ends" };
    format!("{subject}{condition}; {me} can't be used until {until}")
}

// The dots of a `&mut` reference whose pointee a `for` loop's iterator
// reborrows (`for e in v.iter_mut()` with `v: &mut Vec<_>`; #1046, or
// `v.iter()`, shared; #1059): where the head's call lends it, and where
// the loop ends. The iterator holds the reborrow until then, so v can't
// be used (or is read-only) meanwhile, even after the last use of e.
//
// A `&T` passed as it is to the head's adapter (`a.iter_mut().zip(b)`
// with `b: &Vec<_>`; #1076), or one whose pointee the head's call reads
// (`v.iter()` with `v: &Vec<_>`; #1081), is copied into the iterator,
// which reads through the copy until the loop ends. b is a shared
// reference, so it was read-only all along: no "b is read-only until
// the loop ends".
pub fn event_dot_lend_through_ref_to_loop_iterator(ref_name: &String, is_mut: bool, ref_is_mut: bool, pointee_copy: bool) -> String {
    if !ref_is_mut {
        format!(
            "the {1} {0} points to is immutably borrowed by the `for` loop's iterator, through a copy of {0}, until the loop ends",
            styled_name_html(ref_name), held(pointee_copy)
        )
    } else if is_mut {
        format!(
            "the {1} {0} points to is mutably borrowed by the `for` loop's iterator through {0}; {0} can't be used until the loop ends",
            styled_name_html(ref_name), held(pointee_copy)
        )
    } else {
        format!(
            "the {1} {0} points to is immutably borrowed by the `for` loop's iterator through {0} until the loop ends",
            styled_name_html(ref_name), held(pointee_copy)
        )
    }
}

pub fn event_dot_loop_iterator_reacquire_through_ref(ref_name: &String, pointee_copy: bool) -> String {
    format!(
        "the `for` loop's iterator no longer borrows the {1} {0} points to",
        styled_name_html(ref_name), held(pointee_copy)
    )
}

// The same for a field reached through a `&mut` reference
// (`for e in self.items.iter_mut()` with `self: &mut Self`; #1060),
// drawn on the reference's column. Only that field is lent: `self.n
// += 1` in the body compiles, `self.items.len()` doesn't. Through a
// `&T` (`self.items.iter()` with `self: &Self`; #1081) the field was
// read-only all along.
pub fn event_dot_lend_field_through_ref_to_loop_iterator(place: &String, is_mut: bool, ref_is_mut: bool) -> String {
    if !ref_is_mut {
        format!(
            "{0} is immutably borrowed by the `for` loop's iterator until the loop ends",
            styled_name_html(place)
        )
    } else if is_mut {
        format!(
            "{0} is mutably borrowed by the `for` loop's iterator; {0} can't be used until the loop ends",
            styled_name_html(place)
        )
    } else {
        format!(
            "{0} is immutably borrowed by the `for` loop's iterator until the loop ends",
            styled_name_html(place)
        )
    }
}

pub fn event_dot_loop_iterator_reacquire_field_through_ref(place: &String) -> String {
    format!("the `for` loop's iterator no longer borrows {0}", styled_name_html(place))
}

// PartialPrivilege of a variable that only a `for` loop's iterator
// borrows (`for c in s.chars()`, `for (i, a) in v.iter().enumerate()`;
// #871): the iterator has no column, so "being shared by one or more
// variables" sent the reader looking for a variable that isn't there.
pub fn state_borrowed_by_loop_iterator(my_name: &String, holds_value: bool) -> String {
    format!(
        "{0}'s {1} is immutably borrowed by the `for` loop's iterator; {0} is read-only until the loop ends",
        styled_name_html(my_name), held(holds_value)
    )
}

// PartialPrivilege on a `&mut` reference's lifeline: what it points to
// is shared through it (`let r3 = &*r;`), so until those shared borrows
// end r can only do what a shared reference could: read, or mutate
// through interior mutability (`Cell::set`, #1655), but not `*r = …` or
// `r.push(…)` (#313). r owns nothing, so the owner's "r's resource is
// being shared" was wrong.
pub fn state_mut_ref_partial_privilege(my_name: &String, pointee_copy: bool) -> String {
    format!(
        "{0} holds a mutable reference, but the {1} it points to is currently shared through it, so {0} can only use it the way a shared reference can",
        styled_name_html(my_name), held(pointee_copy)
    )
}

// The same while a `for` loop's iterator borrows only a field of what
// r points to (`for e in self.items.iter()` with `self: &mut Self`;
// #1060): the other fields can still be written through r.
pub fn state_mut_ref_field_borrowed_by_loop_iterator(my_name: &String, place: &String, is_mut: bool) -> String {
    let name = styled_name_html(my_name);
    let place = styled_name_html(place);
    let kind = if is_mut { "mutably" } else { "immutably" };
    let access = if is_mut { format!(". {place} can't be used directly during that borrow") } else { String::new() };
    format!("{name} holds a mutable reference, but {place} is {kind} borrowed by the `for` loop's iterator while it or a yielded reference keeps the borrow live{access}")
}

// The same while a reference variable borrows only that field
// (`let r = &mut self.items;`, `let first = self.items.first_mut()
// .unwrap();`; #1073): the rest of what my_name points to can still
// be used through it, so its line keeps its normal style.
pub fn state_mut_ref_field_borrowed_by(my_name: &String, place: &String, borrower: &String, is_mut: bool) -> String {
    if is_mut {
        format!(
            "{0} holds a mutable reference, but {1} is mutably borrowed by {2}, so {1} can't be used while the borrow is live",
            styled_name_html(my_name), styled_name_html(place), styled_name_html(borrower)
        )
    } else {
        format!(
            "{0} holds a mutable reference, but {1} is immutably borrowed by {2} while the borrow is live",
            styled_name_html(my_name), styled_name_html(place), styled_name_html(borrower)
        )
    }
}

// The same while a reference variable (or a value holding a borrow)
// borrows several fields of what my_name points to (`let it =
// self.items.iter().chain(self.other.iter());`, `let p =
// r.other.iter_mut().zip(r.items.iter());`; #1080): the other fields
// can still be used through it. `places` pairs each field with whether
// it is borrowed mutably.
pub fn state_mut_ref_fields_borrowed_by(my_name: &String, places: &[(String, bool)], borrower: &String) -> String {
    if let [(place, is_mut)] = places {
        return state_mut_ref_field_borrowed_by(my_name, place, borrower, *is_mut);
    }
    fields_borrowed(my_name, places, &styled_name_html(borrower), "while the borrow is live")
}

// The same when a `for` loop's iterator took over that value (`for (o,
// i) in pairs`; #1080).
pub fn state_mut_ref_fields_borrowed_by_loop_iterator(my_name: &String, places: &[(String, bool)]) -> String {
    if let [(place, is_mut)] = places {
        return state_mut_ref_field_borrowed_by_loop_iterator(my_name, place, *is_mut);
    }
    fields_borrowed(my_name, places, "the `for` loop's iterator", "while it or a yielded reference keeps the borrow live")
}

fn fields_borrowed(my_name: &String, places: &[(String, bool)], borrower: &str, until: &str) -> String {
    let names = |m: bool| -> Vec<String> {
        places.iter().filter(|(_, x)| *x == m).map(|(p, _)| styled_name_html(p)).collect()
    };
    let (muts, shared) = (names(true), names(false));
    let me = styled_name_html(my_name);
    if shared.is_empty() {
        format!(
            "{} holds a mutable reference, but {} are mutably borrowed by {}, so they can't be used {}",
            me, join_and(&muts), borrower, until
        )
    } else if muts.is_empty() {
        format!(
            "{} holds a mutable reference, but {} are immutably borrowed by {} {}",
            me, join_and(&shared), borrower, until
        )
    } else {
        let verb = |v: &Vec<String>| if v.len() == 1 { "is" } else { "are" };
        format!(
            "{0} holds a mutable reference, but {1} {2} mutably borrowed and {3} immutably borrowed by {4} {5}, so {1} can't be used during that borrow",
            me, join_and(&muts), verb(&muts), join_and(&shared), borrower, until
        )
    }
}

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

/// Variable was moved (consumed without being rebound) in at least
/// one branch above. After the conditional Rust treats it as
/// possibly-moved → can't be used.
pub fn event_dot_branch_merge_moved(my_name: &String) -> String {
    let my_name_fmt = styled_name_html(my_name);
    format!(
        "{0} may have been moved (consumed in at least one branch above)",
        my_name_fmt
    )
}

/// The join of a scrutinee temporary that the pattern of some branches
/// moved its value, or part of it, out of (#1386). What is still in it
/// is dropped with it, which its drop says.
pub fn event_dot_branch_merge_temp_moved_out(my_name: &String) -> String {
    format!(
        "The pattern of the branch that ran may have moved {0}'s value, or part of it, into its bindings",
        styled_name_html(my_name)
    )
}

/// The join after branches some of which took elements out of the array
/// with a slice pattern (`[a, _, _] => …`, #1285): the array can't be used
/// as a whole after it, but the elements no pattern takes stay in it.
pub fn event_dot_branch_merge_elems_moved(my_name: &String, moved: &[String], left: &[String], payloads: &std::collections::BTreeMap<String, bool>) -> String {
    let list = |names: &[String]| {
        let fmt: Vec<String> = names.iter().map(|m| styled_name_html(m)).collect();
        match fmt.as_slice() {
            [init @ .., last] if !init.is_empty() => format!("{} and {}", init.join(", "), last),
            _ => fmt.concat(),
        }
    };
    let rest = if left.is_empty() {
        String::new()
    } else {
        format!("; {} {} still in it", list(left), if left.len() > 1 { "are" } else { "is" })
    };
    if moved.iter().any(|n| payloads.contains_key(n)) {
        let what = if matches!(moved, [one] if payloads.get(one) == Some(&true)) { format!("the payload of {}", list(moved)) }
            else { format!("values from {}", list(moved)) };
        return format!("A branch above may have moved {what}, so {} can't be used as a whole{rest}", styled_name_html(my_name));
    }
    format!(
        "{1} may have been moved out of {0} in a branch above, so {0} can't be used as a whole{rest}",
        styled_name_html(my_name), list(moved)
    )
}

/// The end of a branch of type `!` (`return`, `panic!()`, `break`,
/// `continue`, `unreachable!()`) on a variable's column: the path
/// stops here and never reaches the code after the conditional (#317).
/// The bar sits on the column, so the message doesn't name it.
pub fn branch_never_reaches_merge(other_exit: bool) -> String {
    if other_exit {
        return "This branch stops here: it never reaches where the branches join".to_owned();
    }
    "This branch stops here: it returns, panics, breaks or continues, so it never \
     reaches the end of the conditional"
        .to_string()
}

/// Suffix of the scope-end message of a variable that a conditional
/// moved or dropped in every branch: the conditional's join has no dot
/// of its own (no arm carries a line into it, #694), so the reason
/// nothing is dropped is stated here. It's definite: no "maybe", the
/// variable owns nothing after the conditional.
/// `some_diverge`: a branch has type `!` (`return`, `panic!()`) and
/// never gets here; the claim is about the branches that do (#296).
pub fn event_dot_go_out_of_scope_all_moved_suffix(my_name: &String, some_diverge: bool) -> String {
    format!(
        ". No resource is dropped: {0} was moved or dropped in every branch above{1}.",
        styled_name_html(my_name),
        if some_diverge { " that reaches this point" } else { "" }
    )
}

pub fn event_dot_go_out_of_scope_moved_through_conditional(my_name: &str) -> String {
    let name = styled_name_html(my_name);
    format!(". No resource is dropped. {name} was moved or dropped on every path through the conditional that reaches this point.")
}

/// Every branch above contributed a value that ends up in this
/// variable (the `let s = if … { … } else { … };` shape, plus the
/// match-as-rhs analog). After the conditional the variable owns a
/// freshly bound resource regardless of which branch ran.
/// `diverged`: the branches of type `!` (`_ => unreachable!()`,
/// `return`), which produce no value and never get here, as (name, how
/// it leaves) pairs; every branch that does get here bound a value
/// (#296).
pub fn event_dot_branch_merge_bound(my_name: &String, diverged: &[(String, Vec<BranchExit>)], imaginary_else: bool) -> String {
    format!(
        "{0} acquired ownership of a resource{1}",
        styled_name_html(my_name),
        bound_in_branches(diverged, imaginary_else)
    )
}

/// `event_dot_branch_merge_bound` for a reference variable: every
/// branch bound it to a reference, which never owns its referent.
pub fn event_dot_branch_merge_bound_ref(my_name: &String, is_mut: bool, diverged: &[(String, Vec<BranchExit>)], imaginary_else: bool) -> String {
    let kind = if is_mut { "a mutable" } else { "an immutable" };
    format!(
        "{0} is bound to {1} reference{2}",
        styled_name_html(my_name), kind,
        bound_in_branches(diverged, imaginary_else)
    )
}

/// `event_dot_branch_merge_bound` for a Copy variable (`let n = match x
/// { 0 => 1, _ => 2 };`): an `i32` holds a value, not a resource it
/// owns (#316). Matches the per-arm `event_dot_acquire_copyable`.
pub fn event_dot_branch_merge_bound_copy(my_name: &String, diverged: &[(String, Vec<BranchExit>)], imaginary_else: bool) -> String {
    format!(
        "{0} is bound to a value{1}",
        styled_name_html(my_name),
        bound_in_branches(diverged, imaginary_else)
    )
}

/// The "in which branches" tail of the bound-at-merge messages: " (in
/// all branches above)", or, when some branches never get here, "in
/// every branch that reaches this point (the _ arm panicked)".
fn bound_in_branches(diverged: &[(String, Vec<BranchExit>)], imaginary_else: bool) -> String {
    if imaginary_else {
        return " in the matching arm, which always runs".to_owned();
    }
    if diverged.is_empty() {
        return " (in all branches above)".to_owned();
    }
    format!(" in every branch that reaches this point ({})", how_branches_left(diverged))
}

/// "the _ arm panicked", "the if branch returned", "the 0 and 1 arms
/// returned", "the 0 arm returned, the _ arm panicked". Branch names
/// are "If" / "Else" for an `if`, an arm's pattern for a `match`.
fn how_branches_left(diverged: &[(String, Vec<BranchExit>)]) -> String {
    let noun = |name: &String| match name.as_str() {
        "If" => "the if branch".to_owned(),
        "Else" => "the else branch".to_owned(),
        _ => format!("the {} arm", styled_name_html(name)),
    };
    let same_way = diverged.iter().all(|(_, e)| *e == diverged[0].1);
    if same_way && diverged.iter().all(|(n, _)| n != "If" && n != "Else") && diverged.len() > 1 {
        let names: Vec<String> = diverged.iter().map(|(n, _)| styled_name_html(n)).collect();
        format!("the {} arms {}", join_and(&names), exits_verb(&diverged[0].1, true))
    } else {
        diverged.iter()
            .map(|(n, e)| format!("{} {}", noun(n), exits_verb(e, false)))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn join_and(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {}", init.join(", "), last),
    }
}

/// How a branch of type `!` left, as a verb phrase: "returned", "broke
/// out of the loop", "continued to the next iteration", "panicked";
/// several ways: "left early (return, break)".
fn exits_verb(exits: &[BranchExit], plural: bool) -> String {
    match exits {
        [BranchExit::Return] => "returned".to_owned(),
        [BranchExit::Break] => "broke out of the loop".to_owned(),
        [BranchExit::BreakBlock] => "broke out of the labeled block".to_owned(),
        [BranchExit::Continue] => "continued to the next iteration".to_owned(),
        [BranchExit::Panic] => "panicked".to_owned(),
        [BranchExit::Other] | [] => if plural { "never finish" } else { "never finishes" }.to_owned(),
        _ => {
            let mut words: Vec<&str> = exits.iter().map(|e| match e {
                BranchExit::Return => "return",
                BranchExit::Break | BranchExit::BreakBlock => "break",
                BranchExit::Continue => "continue",
                BranchExit::Panic => "panic",
                BranchExit::Other => "a call that never returns",
            }).collect();
            words.dedup();
            format!("left early ({})", words.join(", "))
        }
    }
}

/// Some-moved-some-alive case: at least one branch consumed the
/// variable, at least one didn't. Rust treats the variable as
/// possibly-moved after the conditional (so it can't be used) and
/// inserts an *implicit drop* at the end of every branch where the
/// variable wasn't moved — this keeps the merged state consistent
/// across branches. The drop dot at the join makes that semantics
/// visible; the tooltip names it.
//
// Rust doesn't drop the value at the end of the non-moving branches: it
// keeps a runtime "drop flag" and, at the end of the variable's scope,
// drops the value only if it wasn't moved (#179). The scope-end dot
// says that (`event_dot_go_out_of_scope_maybe_moved`). `value`: it holds
// a value or a reference, which owns nothing to drop.
// `mutable`: only a `let mut` binding can be assigned again (a second
// assignment to an immutable one is E0384). `by_cond`: a let-chain's
// condition, not only a branch, may have moved it (`if let … && { let
// w = s; … }`, #953); see `branch_merge_moved`.
pub fn event_dot_branch_merge_move(
    my_name: &String, value: bool, mutable: bool, note: &str, by_cond: Option<&str>,
    cell: Option<&crate::facts::table::Cell>,
) -> String {
    event_dot_branch_merge_move_on_paths(my_name, value, mutable, note, by_cond, cell, true, false)
}

/// `event_dot_branch_merge_move`, from the join's per-path facts: whether an
/// arm moved the place (`moved_in_arm`; else it was moved above the
/// branches, in a test or before them), and whether the scope-end clause
/// can't be conditioned on "the branch that ran didn't move it" (`any_path`:
/// every arm moved it, or a path moved it and assigned it again).
#[expect(clippy::too_many_arguments, reason = "the join's facts")]
pub fn event_dot_branch_merge_move_on_paths(
    my_name: &String, value: bool, mutable: bool, note: &str, by_cond: Option<&str>,
    cell: Option<&crate::facts::table::Cell>, moved_in_arm: bool, any_path: bool,
) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let reassigned = cell.and_then(|c| c.reassigned);
    let again = if reassigned.is_some() { " until it's assigned again" }
        else if mutable { " (until it's assigned again)" } else { "" };
    if cell.is_some_and(|c| c.cause == Some("imaginary")) {
        return format!("{my_name_fmt} keeps its value at runtime. The borrow checker considers a move on an unreachable path, so {my_name_fmt} can't be used here{again}.");
    }
    let partial = cell.is_some_and(|c| c.init == crate::facts::table::Init::Partly || c.unnamed_maybe);
    let moved = if partial {
        let place = by_cond.unwrap_or("branches");
        format!("{my_name_fmt} may be partially moved above, so it can't be used as a whole after the {place}")
    } else if !moved_in_arm && by_cond.is_none() {
        format!("{my_name_fmt} may have been moved above, so it can't be used after the branches")
    } else {
        branch_merge_moved(&my_name_fmt, by_cond)
    };
    let mut out = format!("{moved}{again}.");
    if value { return out; }

    let (holds, rest) = split_drop_note(note);
    if reassigned.is_some() {
        out.push_str(&format!(" If the assignment runs and {my_name_fmt} still holds its old resource{holds}, that resource is dropped{rest} when {my_name_fmt} is assigned again."));
    }
    if cell.is_some_and(|c| c.unwind_before_write) {
        out.push_str(&format!(" If a panic unwinds before the assignment, cleanup can drop the resource {my_name_fmt} still holds."));
    }
    if reassigned != Some(true) {
        let condition = if partial || by_cond.is_some() || any_path || !moved_in_arm {
            format!("If execution reaches the end of {my_name_fmt}'s scope while it still holds its resource{holds}")
        } else {
            format!("If the branch that ran didn't move it, and execution reaches the end of {my_name_fmt}'s scope with the resource{holds} still held")
        };
        out.push_str(&format!(" {condition}, it is dropped{rest} there."));
    }
    out
}

// `event_dot_branch_merge_move` for a Box whose contents were
// moved out before the branches, some of which gave it a new Box or moved
// it away (#1220): on the paths that didn't move it, it may hold only the
// emptied Box, so what its scope end drops depends on the path.
pub fn event_dot_branch_merge_moved_box_paths(my_name: &String, mutable: bool, by_cond: Option<&str>) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let again = if mutable { " (until it's assigned again)" } else { "" };
    format!(
        "{0}{1}. The Box may no longer hold its original contents.",
        branch_merge_moved(&my_name_fmt, by_cond), again
    )
}

// The start of a join's text for a variable moved on some paths into it:
// "s was moved in at least one branch above, so it can't be used after
// the branches". `by_cond`: a let-chain's condition moved it, possibly
// with no branch body moving it at all (#953): on the path where the
// condition moves s and a later part fails, the branch that runs (the
// else, or the skipped body) doesn't move s, yet s is gone. So it says
// "s may have been moved above, so it can't be used after the if", the
// wording of a Box's contents moved there (#940). A `match` arm's guard
// that moves s and then fails is the same (#247): `by_cond` is the
// conditional's keyword, "if" or "match".
fn branch_merge_moved(name: &str, by_cond: Option<&str>) -> String {
    if let Some(kw) = by_cond {
        format!(
            "{0} may have been moved above, so it can't be used after the {1}",
            name, styled_name_html(&kw.to_owned())
        )
    } else {
        format!("{} was moved in at least one branch above, so it can't be used after the branches", name)
    }
}

// Only a Box's contents (`let w = *e;`), not the Box, were moved out on
// some paths (#921): rustc rejects any use of e after the join (E0382)
// except a new value for `*e` or for e (both need `let mut e`). The join
// doesn't say when (or whether) the old contents are dropped later: a
// later write or move can change that (#1608).
pub fn event_dot_branch_merge_box_contents_moved(my_name: &str, mutable: bool) -> String {
    let name = styled_name_html(my_name);
    let until = if mutable {
        format!(" until {} or {} is assigned again", styled_name_html(&format!("*{}", my_name)), name)
    } else {
        String::new()
    };
    format!("{0}'s contents may have been moved out above, so {0} can't be used as a whole from here on{1}.", name, until)
}

// The first later write may be mandatory, optional, or absent.
fn drop_time(name: &str, reassigned: Option<bool>) -> String {
    match reassigned {
        Some(true) => format!("when {name} is assigned again"),
        Some(false) => format!("when {name} is assigned again (or, if {name} is never assigned again, when {name} goes out of scope)"),
        None => format!("when {name} goes out of scope"),
    }
}

/// Paths at this join can leave the place initialized after a move and store.
/// `every_path`: every branch moved it, and only some gave it a new value
/// (`if c { s = s; } else { drop(s); }`): no branch "didn't move it".
pub fn event_dot_branch_merge_replaced_or_moved(
    my_name: &String, value: bool, mutable: bool, reassigned: Option<bool>, by_cond: Option<&str>, every_path: bool, note: &str,
) -> String {
    let name = styled_name_html(my_name);
    let mut text = if every_path && by_cond.is_none() {
        format!("{name} was moved in every branch above, and only some of them gave it a new value, so it can't be used after the branches")
    } else {
        branch_merge_moved(&name, by_cond)
    };
    text.push_str(if mutable { " until it's assigned again." } else { "." });
    if !value {
        let (holds, rest) = split_drop_note(note);
        text.push_str(&format!(" If {name} still holds a value, its resource{holds} is dropped{rest} {}.", drop_time(&name, reassigned)));
    }
    text
}

// The join of a conditional that gives a new value, in only some of its
// branches, to a variable that may have held none where it started
// (#1034): `if c { drop(s); } if x { s = String::from("b"); }`. After
// it, s holds the new value, the old one (if nothing moved it), or
// nothing: rustc rejects a read of s there (E0382), and a drop flag
// decides what is dropped. `value`, `mutable`: as for
// `event_dot_branch_merge_maybe_init`. `reassigned`: as for
// `event_dot_loop_maybe_init`.
pub fn event_dot_branch_merge_maybe_held(my_name: &String, value: bool, mutable: bool, reassigned: Option<bool>) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let mut out = format!(
        "{0} may have no value after the branches: it may have had none where they start, and only some \
         of them assign it, so it can't be used after the branches{1}.",
        my_name_fmt,
        if mutable { " (until it's assigned again)" } else { "" },
    );
    if !value {
        out.push_str(&format!(
            " If it has one, its resource is dropped {}.",
            drop_time(&my_name_fmt, reassigned),
        ));
    }
    out
}

// ── Maybe-initialized `let x;` locals (#244) ──────────────────────
//
// `let mut s; if c { s = String::from("a"); }`: after the `if`, s holds
// a value on the path that assigned it and none on the other. rustc
// rejects any read of s there (E0381, "possibly-uninitialized"), and
// keeps a runtime drop flag for it, like for a maybe-moved variable: s's
// next assignment, or else its scope end, drops the old value only if
// there is one. The wording mirrors the maybe-moved messages above.

// `moved` (all four): another branch assigned s and then moved its
// value away, so the drop also needs s not to have been moved there.
fn assigned_in_branch_that_ran(moved: bool) -> &'static str {
    if moved { "assigned it and didn't move it" } else { "assigned it" }
}

pub fn event_dot_branch_merge_mixed_init(
    name: &str, cell: &crate::facts::table::Cell, drops: bool, mutable: bool, note: &str,
) -> String {
    let mixed = cell.mixed_init.expect("a mixed initialization history");
    let mut out = state_maybe_init(name, cell);
    out.push_str(if mutable { " until it's assigned again." } else { "." });
    let me = styled_name_html(name);
    if mixed.assigned_in_some_arms {
        out.push_str(&format!(" {me} was assigned a value in only some of the branches above."));
    }
    if drops && mixed.may_hold_value_at_runtime {
        let (holds, rest) = split_drop_note(note);
        if cell.reassigned.is_some() {
            out.push_str(&format!(" If {me} is assigned again while it still holds a value, its resource{holds} is dropped{rest} at the assignment."));
        }
        out.push_str(&format!(" If {me} still holds a value when it goes out of scope, its resource{holds} is dropped{rest} there."));
    }
    out
}

// The join of the conditional. `value`: s holds a Copy value, a
// reference or another value with nothing to drop, so nothing is ever
// dropped. `mutable`: s can be assigned again (an immutable `let s;`
// can't be: a second assignment is E0384).
pub fn event_dot_branch_merge_maybe_init(my_name: &String, value: bool, mutable: bool, moved: bool, note: &str) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let mut out = format!(
        "{0} was assigned a value in only some of the branches above, so it can't be used after \
         the branches{1}.",
        my_name_fmt,
        if mutable { " (until it's assigned again)" } else { "" }
    );
    if !value {
        let (holds, rest) = split_drop_note(note);
        out.push_str(&format!(
            " If the branch that ran {3}, its resource{1} is dropped{2} when {0} goes out of scope.",
            my_name_fmt, holds, rest, assigned_in_branch_that_ran(moved)
        ));
    }
    out
}

// ── Temporaries a `let` extends through a branch (#1397) ─────────
//
// `let r = if c { &String::from("x") } else { &s };`: Rust extends the
// String temporary the if branch borrows to the end of the enclosing
// block (since 1.79), but only that path makes it, so a drop flag
// decides whether it is dropped there. Drawn like a `let x;` assigned in
// that branch only (#244). `made_at`: the line the branch makes it on.

fn temp_made_in(made_at: Option<usize>) -> String {
    match made_at {
        Some(l) => format!("the branch that made it (line {}) ran", l),
        None => "the branch that made it ran".to_owned(),
    }
}

// The join.
pub fn event_dot_branch_merge_temp_made(my_name: &String, made_at: Option<usize>) -> String {
    format!(
        "{0} exists after the branches only if {1}. If it did, it lives until the end of the \
         enclosing block: a let borrowed it, so it is kept alive past the end of its statement.",
        styled_name_html(my_name), temp_made_in(made_at)
    )
}

// Its scope end, with the drop flag's drop.
pub fn event_dot_go_out_of_scope_temp_made(my_name: &String, made_at: Option<usize>, flag: bool) -> String {
    let flag_clause = if flag { " (Rust tracks this with a runtime drop flag)" } else { "" };
    format!(
        "{0} goes out of scope at the end of the block: a let borrowed it, so it was kept alive \
         past the end of its statement. It is dropped here only if {1}{flag_clause}.",
        styled_name_html(my_name), temp_made_in(made_at)
    )
}

// `event_dot_branch_merge_maybe_init` when s is assigned again before it
// goes out of scope: the old value, if there is one, is dropped at that
// assignment instead. `maybe`: the next assignment is in a branch of a
// later conditional, so on the other paths it's dropped at scope end.
pub fn event_dot_branch_merge_maybe_init_then_reassigned(my_name: &String, maybe: bool, moved: bool) -> String {
    format!(
        "{0} was assigned a value in only some of the branches above, so it can't be used after \
         the branches until it's assigned again. If the branch that ran {2}, its resource \
         is dropped {1}.",
        styled_name_html(my_name),
        drop_time(&styled_name_html(my_name), Some(!maybe)),
        assigned_in_branch_that_ran(moved)
    )
}

// That next assignment (`event_dot_owner_drop_at_reassign_maybe_moved`'s
// counterpart).
pub fn event_dot_owner_drop_at_reassign_maybe_init(my_name: &String, note: &str, moved: bool) -> String {
    let (holds, rest) = split_drop_note(note);
    format!(
        "{0} acquires ownership of a new resource. Its previous resource{1} is dropped{2} here only \
         if {0} was assigned in the branch that ran{3} (Rust tracks this with a runtime drop flag).",
        styled_name_html(my_name), holds, rest,
        if moved { " and wasn't moved there" } else { "" }
    )
}

// Its scope end, when it isn't assigned again
// (`event_dot_go_out_of_scope_maybe_moved`'s counterpart).
pub fn event_dot_go_out_of_scope_maybe_init(my_name: &String, note: &str, moved: bool) -> String {
    let (holds, rest) = split_drop_note(note);
    format!(
        "{0} goes out of scope. Its resource{1} is dropped{2} here only if {0} was assigned in the \
         branch that ran{3} (Rust tracks this with a runtime drop flag).",
        styled_name_html(my_name), holds, rest,
        if moved { " and wasn't moved there" } else { "" }
    )
}

// The join when every branch that assigned s moved its value away: s
// holds nothing after it, on any path.
pub fn event_dot_branch_merge_init_all_moved(my_name: &String, mutable: bool) -> String {
    format!(
        "{0} was assigned a value in only some of the branches above, and each of them moved it \
         away, so {0} holds nothing after the branches{1}.",
        styled_name_html(my_name),
        if mutable { " (until it's assigned again)" } else { "" }
    )
}

// Its scope end.
pub fn event_dot_go_out_of_scope_init_all_moved(my_name: &String) -> String {
    format!(
        "{0} goes out of scope. No resource is dropped: each branch above that assigned {0} moved it away.",
        styled_name_html(my_name)
    )
}

// ── `let x;` locals assigned in a loop (#786) ─────────────────────
//
// `let mut s; for … { s = String::from("x"); }`: the first time round,
// the assignment initializes s; later times round, it first drops the
// String an earlier iteration assigned, if s still holds it. After the
// loop s holds a value only if the loop assigned it (a `while` / `for`
// may not run at all, a `break` may come first): rustc rejects a read
// there (E0381), and a drop flag decides what's dropped.

// The assignment in the loop body, drawn as a drop on its dot (the
// acquire's text is listed with it).
pub fn event_dot_init_drops_earlier_iteration(my_name: &String, flag: bool) -> String {
    format!(
        "On a later iteration of the loop, the resource an earlier iteration gave {0} is dropped \
         here first, if {0} still holds it{1}.",
        styled_name_html(my_name),
        if flag { " (Rust tracks this with a runtime drop flag)" } else { "" }
    )
}

// Where the loop ends. `value`, `mutable`: as for
// `event_dot_branch_merge_maybe_init`. `reassigned`: s is assigned
// again before its scope ends, on every path (`Some(true)`) or only in
// a branch of a later conditional (`Some(false)`).
//
// `before_loop`: s only may have held a value as the loop started (a
// branch above moved it on some paths, #1012), `Some(by_cond)` (see
// `moved_above`): after the loop s holds one if the loop assigned it or
// if nothing moved it before.
pub fn event_dot_loop_maybe_init(my_name: &String, value: bool, mutable: bool, reassigned: Option<bool>, before_loop: Option<bool>, prior_assignment: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let mut out = format!(
        "{0} may have no value after the loop: {2}the loop may end before assigning it, so it can't be \
         used after the loop{1}.",
        my_name_fmt,
        if mutable { " (until it's assigned again)" } else { "" },
        match before_loop {
            Some(by_cond) => format!("{} may have moved it, and ", moved_above_maybe(by_cond)),
            None if prior_assignment => "it may have been left unassigned before the loop, and ".to_owned(),
            None => String::new(),
        }
    );
    if !value {
        let condition = if prior_assignment {
            "it holds a resource after the loop".to_owned()
        } else {
            format!("the loop assigned it{}", or_not_moved_above(before_loop))
        };
        out.push_str(&format!(" If {condition}, its resource is dropped {}.", drop_time(&my_name_fmt, reassigned)));
    }
    out
}

// Where a loop inside another ends, for a variable declared before the
// outer one that may hold nothing where this loop starts (on the outer
// loop's first time round, a branch above may have moved it) and that
// this loop may end before assigning (#1032). Whatever value it has
// here, from this loop or from the outer loop's time round before, is
// dropped by its next assignment (in the outer loop's body, or this
// loop's next run), or at its scope end: nothing can move it before it
// is assigned again.
pub fn event_dot_loop_maybe_init_nested(my_name: &String, value: bool, mutable: bool) -> String {
    let my_name_fmt = styled_name_html(my_name);
    let mut out = format!(
        "{0} may have no value after the loop: it may have none where the loop starts, and the loop \
         may end before assigning it, so it can't be used after the loop{1}.",
        my_name_fmt,
        if mutable { " (until it's assigned again)" } else { "" },
    );
    if !value {
        out.push_str(&format!(
            " If it has one, its resource is dropped {}.",
            drop_time(&my_name_fmt, Some(false))
        ));
    }
    out
}

// The next assignment after the loop.
// `before_loop`: as for `event_dot_loop_maybe_init`.
pub fn event_dot_owner_drop_at_reassign_after_loop(my_name: &String, note: &str, before_loop: Option<bool>) -> String {
    let (holds, rest) = split_drop_note(note);
    format!(
        "{0} acquires ownership of a new resource. Its previous resource{1} is dropped{2} here only \
         if the loop above assigned {0}{3} (Rust tracks this with a runtime drop flag).",
        styled_name_html(my_name), holds, rest, or_not_moved_above(before_loop)
    )
}

// `event_dot_owner_drop_at_reassign_maybe_entry` in a loop inside
// another that s was declared before (#1019): a run of the inner loop
// may follow an earlier one that gave s a value, so the first time
// round it isn't only the branch above that decides. When the loops
// never move s (`moves` false), s holds a value here unless the branch
// above moved it and nothing gave s a new one since; otherwise only the
// drop flag knows.
pub fn event_dot_owner_drop_at_reassign_outer_loop(my_name: &String, note: &str, by_cond: bool, moves: bool) -> String {
    let (holds, rest) = split_drop_note(note);
    let name = styled_name_html(my_name);
    format!(
        "{0} acquires ownership of a new resource. Its previous resource{1} is dropped{2} here only if \
         {0} still holds it (Rust tracks this with a runtime drop flag){3}.",
        name, holds, rest,
        if moves {
            String::new()
        } else {
            format!(": it does unless {} moved it and {} hasn't been assigned since", moved_above_maybe(by_cond), name)
        }
    )
}

// After a loop that may end after a time round that moved s, when other
// time rounds (or the path into the loop) leave s holding a value
// (`MaybeMovedAt::LoopRound { kept: true }`, #1019): "only if nothing
// above moved it" would read as if one move anywhere above settled it.
pub fn event_dot_go_out_of_scope_maybe_kept(my_name: &String, note: &str) -> String {
    let (holds, rest) = split_drop_note(note);
    format!(
        "{0} goes out of scope. Its resource{1} is dropped{2} here only if {0} still holds it \
         (Rust tracks this with a runtime drop flag).",
        styled_name_html(my_name), holds, rest
    )
}

// The next assignment after such a loop.
pub fn event_dot_owner_drop_at_reassign_maybe_kept(my_name: &String, note: &str) -> String {
    let (holds, rest) = split_drop_note(note);
    format!(
        "{0} acquires ownership of a new resource. Its previous resource{1} is dropped{2} here only if \
         {0} still holds it (Rust tracks this with a runtime drop flag).",
        styled_name_html(my_name), holds, rest
    )
}

pub fn event_dot_owner_drop_at_reassign_if_initialized(my_name: &str, note: &str) -> String {
    let (holds, rest) = split_drop_note(note);
    let name = styled_name_html(my_name);
    format!("{name} acquires ownership of a new resource. Its previous resource{holds} is dropped{rest} here if it still holds it.")
}

// Its scope end, when it isn't assigned again.
pub fn event_dot_go_out_of_scope_after_loop(my_name: &String, note: &str, before_loop: Option<bool>) -> String {
    let (holds, rest) = split_drop_note(note);
    format!(
        "{0} goes out of scope. Its resource{1} is dropped{2} here only if the loop above assigned \
         {0}{3} (Rust tracks this with a runtime drop flag).",
        styled_name_html(my_name), holds, rest, or_not_moved_above(before_loop)
    )
}

// " or no branch above moved it" for `before_loop` (see
// `event_dot_loop_maybe_init`).
fn or_not_moved_above(before_loop: Option<bool>) -> String {
    match before_loop {
        Some(by_cond) => format!(" or {} moved it", moved_above(by_cond)),
        None => String::new(),
    }
}

// "A branch above" / "Something above": what may have moved a variable
// before a loop (`moved_above`'s counterpart).
fn moved_above_maybe(by_cond: bool) -> &'static str {
    if by_cond { "something above" } else { "a branch above" }
}

// A reassignment in a loop body, first thing the body does to s, where
// s only may hold a value as the loop starts (a branch above moved it
// on some paths, #1012): the first time round the old value is there
// only if no branch above moved it; a later time round, only if the
// time round before left s holding one (it may have moved it, or given
// it a new one). Starts ". Its previous " (`reassign_subsumes_acquire`).
pub fn event_dot_owner_drop_at_reassign_maybe_entry(my_name: &String, note: &str, by_cond: bool) -> String {
    let (holds, rest) = split_drop_note(note);
    format!(
        "{0} acquires ownership of a new resource. Its previous resource{1} is dropped{2} here only if \
         {0} still holds it (Rust tracks this with a runtime drop flag): the first time round the loop, \
         only if {3} moved it; a later time round, only if the time round before left {0} holding one.",
        styled_name_html(my_name), holds, rest, moved_above(by_cond)
    )
}

// Scope end of a variable that was moved on some paths of a conditional
// and not on others: whether anything is dropped is decided at runtime
// by a drop flag (#179).
pub fn event_dot_go_out_of_scope_maybe_moved(my_name: &String, note: &str, by_cond: bool) -> String {
    let (holds, rest) = split_drop_note(note);
    format!(
        "{0} goes out of scope. Its resource{1} is dropped{2} here only if {3} moved it \
         (Rust tracks this with a runtime drop flag).",
        styled_name_html(my_name), holds, rest, moved_above(by_cond)
    )
}

// `let r = loop { let k = …; if c { break k; } };` (#431): the
// `break` moves `k`, declared inside the loop, to the loop's receiver.
// That is drawn where the loop ends, which is also where `k` goes out
// of scope on the iterations that don't break (they drop it there).
// The same when the loop is what the function returns (#1171).
pub fn event_dot_break_out_move_to_caller(my_name: &String, value: bool) -> String {
    format!(
        "{0}'s {1} is moved to the caller by the {2} that ends the loop, which the function returns",
        styled_name_html(my_name),
        if value { "value" } else { "resource" },
        styled_name_html(&"break".to_owned())
    )
}

pub fn event_dot_break_out_move(my_name: &String, to: &String, value: bool) -> String {
    format!(
        "{0}'s {1} is moved to {2} by the {3} that ends the loop",
        styled_name_html(my_name),
        if value { "value" } else { "resource" },
        styled_name_html(to),
        styled_name_html(&"break".to_owned())
    )
}

pub fn event_dot_break_out_go_out_of_scope(my_name: &String) -> String {
    format!(
        "{0} goes out of scope. Its resource is dropped here on every iteration that doesn't end the loop.",
        styled_name_html(my_name)
    )
}

// The same at the end of a labeled block (#1288): `'blk: { let k = ..;
// if c { break 'blk k; } .. }`. Leaving the block through that `break`
// moves k (or a field of it) out; reaching the block's end drops it.
pub fn event_dot_block_break_out_go_out_of_scope(my_name: &String, alt: &crate::svg_generator::data::BreakAlt) -> String {
    format!(
        "{0} goes out of scope. Its resource is dropped as the block ends, unless the block ended with {1}",
        styled_name_html(my_name), alt_how(alt)
    )
}

// The struct a field of which such a way out carries out (`break 'blk
// g.name`): that way drops the rest of it as it leaves the block.
pub fn event_dot_block_break_out_part_go_out_of_scope(my_name: &String, alt: &crate::svg_generator::data::BreakAlt, part: &String) -> String {
    format!(
        "{0} goes out of scope. Its resource is dropped as the block ends (if the block ended with {1}, that moved {2} out first, and only the rest of {0} is dropped)",
        styled_name_html(my_name), alt_how(alt), styled_name_html(part)
    )
}

pub fn event_dot_block_break_out_go_out_of_scope_moved(my_name: &String) -> String {
    format!(
        "{0} goes out of scope. No resource is dropped: on the way to the block's end, {0} was moved above.",
        styled_name_html(my_name)
    )
}

pub fn event_dot_block_break_out_go_out_of_scope_maybe_moved(my_name: &String, note: &str, alt: &crate::svg_generator::data::BreakAlt) -> String {
    let (holds, rest) = split_drop_note(note);
    format!(
        "{0} goes out of scope. Unless the block ended with {3}, its resource{1} is dropped{2} as the block ends \
         only if no branch above moved it (Rust tracks this with a runtime drop flag).",
        styled_name_html(my_name), holds, rest, alt_how(alt)
    )
}

// `slice = &mut slice[1..];` / `s = &s[1..];` (#1123): the reference now
// points to part of what it pointed to. The new reference is a reborrow
// through the old one, so the loan of `lender` goes on until the
// reference's last use; nothing is given back here.
pub fn event_dot_resliced_in_place(my_name: &String, lender: &String, mutable: bool, part: bool) -> String {
    format!(
        "{0} now points to {3} (a reborrow through {0} itself). \
         It still borrows from {1}, so {1} stays {2} borrowed while {0} is in use",
        styled_name_html(my_name), styled_name_html(lender), if mutable { "mutably" } else { "immutably" },
        if part { "part of the data it pointed to" } else { "the same data again" }
    )
}

// The same when the loop body moved it before reaching its end (#1156):
// on the iterations that don't end the loop it holds nothing here.
pub fn event_dot_break_out_go_out_of_scope_moved(my_name: &String) -> String {
    format!(
        "{0} goes out of scope. No resource is dropped: on the iterations that don't end the loop, {0} was moved above.",
        styled_name_html(my_name)
    )
}

// ... or moved on some paths through the loop body only: the drop flag
// decides on those iterations (#1156).
pub fn event_dot_break_out_go_out_of_scope_maybe_moved(my_name: &String, note: &str) -> String {
    let (holds, rest) = split_drop_note(note);
    format!(
        "{0} goes out of scope. On the iterations that don't end the loop, its resource{1} is dropped{2} here \
         only if no branch above moved it (Rust tracks this with a runtime drop flag).",
        styled_name_html(my_name), holds, rest
    )
}

/// A reference parameter a returned `if` / `match` doesn't return on
/// this path, tied to the result by the signature's lifetime (#775).
/// A struct's field on the row a call borrows the whole struct (#1311):
/// the field is borrowed with it, for the call, and may be changed
/// through a mutable borrow (`reset(&mut self)` writes `self.n`).
pub fn event_dot_lent_with_parent(my_name: &String, parent: &str, to: &str, mutable: bool) -> String {
    let (me, p, t) = (styled_name_html(my_name), styled_name_html(parent), styled_name_html(to));
    if mutable {
        format!("{0} is mutably borrowed along with {1} by {2}, which may change {0}; the borrow ends here", me, p, t)
    } else {
        format!("{0} is immutably borrowed along with {1} by {2}, which can read {0}; the borrow ends here", me, p, t)
    }
}

pub fn event_dot_tied_param_note(my_name: &String, lifetime: &str, inputs: TiedInputs) -> String {
    let name = styled_name_html(my_name);
    let input = if inputs.reassigned { format!("The reference originally passed as {name}") } else { name };
    if inputs.nested {
        return format!("{input} isn't returned on this path. The signature ties references carried by the inputs to the result lifetime {lifetime}, so the caller keeps their referents borrowed while it uses the result.");
    }
    let (which, kept) = match (inputs.count, inputs.total) {
        (1, _) => ("this input", "it"),
        (2, 2) => ("both inputs", "both"),
        (2, _) => ("two input references", "both"),
        _ => ("these inputs", "them"),
    };
    format!(
        "{input} isn't returned on this path. The signature ties {which} to the result lifetime {lifetime}, so the caller keeps {kept} borrowed while it uses the result."
    )
}

/// The `else` block of a lone `if let` whose pattern always matches is
/// dead code (#987): it never runs, so what it does to `my_name` isn't
/// drawn. Its first line there says so (a dot, not a drop).
pub fn event_dot_dead_else_note(my_name: &String) -> String {
    format!(
        "The `if let` pattern above always matches, so this else branch never runs: nothing in it happens to {0}",
        styled_name_html(my_name)
    )
}

/// D15: the note on a stroke drawn beside rows that never run (dead code
/// the borrow checker still checks): the path that runs jumps over them.
/// `rows`: the dead rows it goes around, as `(first, last)` ranges.
pub fn jump_stroke_note(rows: &[(usize, usize)]) -> String {
    let ranges: Vec<String> = rows.iter().map(|&(first, last)|
        if first >= last { format!("L{first}") } else { format!("L{first}\u{2013}L{last}") }).collect();
    let rows = match ranges.as_slice() {
        [.., last] if ranges.len() > 1 => format!("{} and {last}", ranges[..ranges.len() - 1].join(", ")),
        _ => ranges.concat(),
    };
    format!("This path goes around {rows}, code that never runs (the borrow checker still checks it).")
}

pub fn event_dot_imaginary_change(name: &String, assigned: bool, usable: bool) -> String {
    let me = styled_name_html(name);
    let change = if assigned { "would replace its value" } else { "would move its value" };
    let mut title = format!("{me} keeps its value at runtime. The unreachable else arm {change}");
    if usable {
        title.push_str(&format!(". The borrow checker allows {me} to be used after the conditional"));
    }
    title
}

pub fn event_dot_borrowck_maybe_moved(name: &String) -> String {
    let me = styled_name_html(name);
    format!("The borrow checker treats {me} as possibly moved here, so {me} can't be used here")
}

pub fn event_dot_imaginary_initializer(name: &String) -> String {
    let me = styled_name_html(name);
    format!("The `if let` pattern always matches. When the matching arm yields a value, the let binding gives that value to {me} after the conditional")
}

pub fn event_dot_scrutinee_move_scope_end(name: &String) -> String {
    let me = styled_name_html(name);
    format!(". No resource is dropped. {me} was moved while evaluating the scrutinee, before the pattern matched.")
}

/// A `for` loop's pattern leaves `parts` of each element unbound (`.1`
/// in `for (f, _) in v`; empty: the whole element, `for _ in v`, #1434):
/// Rust drops them at the end of each pass, with what is left of that
/// pass's element.
pub fn event_dot_pass_rest_drop(parts: &[String]) -> String {
    if parts.is_empty() {
        return "At the end of each pass, the element that pass took is dropped: the pattern `_` doesn't bind it".to_owned();
    }
    let shown: Vec<String> = parts.iter().map(|p| format!("`{}`", p)).collect();
    let (list, verb, pron) = match shown.len() {
        1 => (shown[0].clone(), "is", "it"),
        n => (format!("{} and {}", shown[..n - 1].join(", "), shown[n - 1]), "are", "them"),
    };
    format!("At the end of each pass, the {0} of that pass's element {1} dropped: the pattern doesn't move {2} out", list, verb, pron)
}

/// A write to `lender` drawn inside its borrow by `borrower`, on a path
/// where that loan is already dead (#796): `let mut c = &x; if cond { x
/// = 2; c = &y; } println!("{}", c);`. The diagram gives a loan one end,
/// the latest over the paths, as the borrow checker does; on the write's
/// path `borrower` gets a new reference (`repoint`: its line, and whether
/// that is before the write) before it is used again, or isn't used
/// again (None). Starts with DEAD_LOAN_NOTE_START (see merged_dot_title).
pub fn event_dot_dead_loan_note(lender: &String, borrower: &String, repoint: Option<(usize, bool)>) -> String {
    let (x, c) = (styled_name_html(lender), styled_name_html(borrower));
    match repoint {
        Some((n, true)) => format!(
            "{DEAD_LOAN_NOTE_START} {c} was given a new reference on line {n}, so {c}'s borrow of {x} is already over here; {x} stays borrowed only on paths that skip line {n}"
        ),
        Some((n, false)) => format!(
            "{DEAD_LOAN_NOTE_START} {c} is given a new reference on line {n} before it is used again, so {c}'s borrow of {x} is already over here; {x} stays borrowed only on paths that skip line {n}"
        ),
        None => format!(
            "{DEAD_LOAN_NOTE_START} {c} isn't used again, so {c}'s borrow of {x} is already over here; {x} stays borrowed only on the other paths"
        ),
    }
}

pub const DEAD_LOAN_NOTE_START: &str = "On this path";

// Merge dot for a variable that no branch above moved (#179; this used
// to be an empty tooltip).
pub fn event_dot_branch_merge_unchanged(my_name: &String) -> String {
    format!("{0} isn't moved in any of the branches above", styled_name_html(my_name))
}
// An initialized join can have moves and assignments on reaching paths.
pub fn event_dot_branch_merge_reassigned_after_move(my_name: &str, leavers: &[Vec<BranchExit>]) -> String {
    let name = styled_name_html(my_name);
    let mut text = format!("{name} holds a value after the branches. On every path that reaches this point, any move out of {name} was followed by an assignment");
    if !leavers.is_empty() {
        let reason = leavers_never_got_here("moved", &name, leavers);
        text.push_str(&format!(". {}", reason.replacen("the ", "The ", 1)));
    }
    text
}

pub fn event_dot_branch_merge_assigned_in_test(my_name: &str, every_path: bool) -> String {
    let name = styled_name_html(my_name);
    if every_path {
        format!("{name} was assigned during the test above and holds a value on every path that reaches this point")
    } else {
        format!("An assignment above leaves {name} holding a value on every path that reaches this point")
    }
}

// Extra text for a column label: for a subscript (`s₂`), a variable
// that shadows an earlier one of the same name (`let s` while the first
// `s` is in scope, see `binding_name`); for a column of a variable whose
// same-named variables in separate scopes are a different kind of value
// and have columns of their own (#598), that it is a different variable
// from those. Empty for any other name.
pub fn shadowed_name_note(name: &String, note: Option<&crate::svg_generator::data::ShadowNote>) -> String {
    let Some(note) = note else { return String::new() };
    let mut out = String::new();
    if let (Some((base, _)), Some(shadowed)) = (crate::expr_visitor_utils::split_numbered_name(name), &note.shadows) {
        let base = String::from(crate::expr_visitor_utils::written_name(base));
        let declared = match note.lines.as_slice() {
            [one] => format!("a new variable named {}, declared on line {}", styled_name_html(&base), one),
            many => {
                let (last, init) = many.split_last().unwrap();
                let init: Vec<String> = init.iter().map(|l| l.to_string()).collect();
                format!(
                    "a new variable named {}, declared on lines {} and {} (in different branches or blocks, so only one exists at a time)",
                    styled_name_html(&base), init.join(", "), last
                )
            }
        };
        out += &format!(". {0} shadows {1}: it is {2}", styled_name_html(name), styled_name_html(shadowed), declared);
    }
    if let Some((last, init)) = note.apart_from.split_last() {
        let lines = if init.is_empty() {
            format!("line {}", last)
        } else {
            let init: Vec<String> = init.iter().map(|l| l.to_string()).collect();
            format!("lines {} and {}", init.join(", "), last)
        };
        out += &format!(
            ". A different variable from the {0} declared on {1} (separate scopes, so only one exists at a time)",
            styled_name_html(name), lines
        );
    }
    out
}

// Merge dot for a reference declared before the conditional whose
// borrow ended in each arm, at its last use there or, in an arm that
// doesn't use it, as the arm starts.
pub fn event_dot_branch_merge_borrow_ended(my_name: &String) -> String {
    format!("{0}'s borrow ended in each branch above", styled_name_html(my_name))
}

// Merge dot for a reference whose borrow ended before the conditional,
// given a new one in some arms that ended there (#1524).
pub fn event_dot_branch_merge_borrow_ended_before(my_name: &String) -> String {
    format!("{0}'s borrow ended before the branches above, and each borrow a branch gave {0} ended in that branch", styled_name_html(my_name))
}

// Merge dot for a reference whose branches above leave it in different
// states (its borrow ended in some, `let r;` assigned in some, #1612;
// re-pointed in one, #1615). It says only where the conditional ends:
// not which paths get here (an arm may return, break or panic), nor
// what each left in the reference.
pub fn event_dot_branch_merge_conditional_ends() -> String {
    String::from("The conditional above ends here")
}

// Dot where a conditional ends whose branches all diverge, some by
// `break`ing out of the loop around it (#1296): nothing gets here, but the
// column goes on after the loop, from the branches that break.
pub fn event_dot_branch_merge_after_break(my_name: &String, breaking: usize) -> String {
    format!(
        "No branch above reaches this point: {0} goes on after the loop from the {1}",
        styled_name_html(my_name),
        if breaking == 1 { "branch that breaks out of it" } else { "branches that break out of it" },
    )
}

pub fn both_branches_break(name: &str, label: &str, supplied: bool) -> String {
    let arm = arm_name_html(label);
    let name = styled_name_html(name);
    if supplied {
        format!("Both branches break out of the loop. No branch above reaches this point. The {arm} branch supplies a reborrow through {name} as the loop result")
    } else {
        format!("Both branches break out of the loop. No branch above reaches this point. {name} goes on after the loop from the {arm} branch")
    }
}

// Dashed rest of an `if` / `match` arm after the borrow held by a
// reference declared before the conditional has ended in that arm (or
// before the conditional, until an arm gives it a new one, #1393).
pub fn state_ref_borrow_ended(my_name: &String) -> String {
    format!("{0}'s borrow has ended on this path", styled_name_html(my_name))
}

pub fn state_ref_without_live_borrow(name: &String) -> String {
    format!("{}. Its reference slot is still initialized.", state_ref_borrow_ended(name))
}

// Merge dot for a variable that was moved only in branches of type `!`
// (`if n > 0 { return s; }`, #318): those never get here, so on every
// path that does it still holds what it held before. `leavers`: how
// each such branch left. A reference never owns anything, so it
// "holds its reference" instead.
pub fn event_dot_branch_merge_kept(my_name: &String, is_ref: Option<bool>, value: bool, leavers: &[Vec<BranchExit>]) -> String {
    let name = styled_name_html(my_name);
    let holds = match is_ref {
        Some(true) => format!("{} still holds its mutable reference here", name),
        Some(false) => format!("{} still holds its reference here", name),
        // A value with nothing to drop is a "value", not a "resource" (#484).
        None if value => format!("{} still owns its value here", name),
        None => format!("{} still owns its resource here", name),
    };
    format!("{}: {}", holds, leavers_never_got_here("moved", &name, leavers))
}

// "the branch that moved s returned before reaching this point", "the
// branches that assigned x never finish, so they don't reach this
// point": why what the branches in `leavers` (how each left) did to
// the variable `name` doesn't show at the join. `verb`: what they did.
fn leavers_never_got_here(verb: &str, name: &str, leavers: &[Vec<BranchExit>]) -> String {
    let plural = leavers.len() > 1;
    let mut all: Vec<BranchExit> = leavers.iter().flatten().copied().collect();
    all.sort();
    all.dedup();
    let exits = if leavers.iter().all(|e| *e == leavers[0]) { leavers[0].clone() } else { all };
    let subject = if plural { format!("the branches that {} {}", verb, name) } else { format!("the branch that {} {}", verb, name) };
    match exits.as_slice() {
        [BranchExit::Other] | [] => format!(
            "{} {}, so {} reach this point",
            subject, exits_verb(&exits, plural), if plural { "they don't" } else { "it doesn't" }
        ),
        _ => format!("{} {} before reaching this point", subject, exits_verb(&exits, plural)),
    }
}

pub fn event_dot_unchanged_shared_reference(name: &str) -> String {
    let name = styled_name_html(name);
    format!("None of the branches above assigned {name}. It still holds its shared reference")
}

// Join of a conditional for a `let x;` local that has no value on any
// path that gets here (#919; this used to be an empty tooltip).
// `leavers`: how each branch that assigned it left (`if c { x = …;
// return; }`, a let-else's `else` block); none: no branch assigned it.
pub fn event_dot_branch_merge_still_unassigned(my_name: &String, leavers: &[Vec<BranchExit>]) -> String {
    let name = styled_name_html(my_name);
    if leavers.is_empty() {
        return format!("{} still has no value here: none of the branches above assigned it", name);
    }
    format!("{} still has no value here: {}", name, leavers_never_got_here("assigned", &name, leavers))
}

// Join of a conditional for a `let x;` local that may or may not have a
// value as the conditional starts (an `if` or a loop above may have
// assigned it), where the branches that assigned it return or panic
// (#1037, #1293): the paths that get here leave it as it was.
pub fn event_dot_branch_merge_maybe_still_unassigned(my_name: &String, leavers: &[Vec<BranchExit>]) -> String {
    let name = styled_name_html(my_name);
    format!(
        "{} may still have no value here: {}",
        name, leavers_never_got_here("assigned", &name, leavers)
    )
}

// The same where the branches that leave drop it instead (`if d {
// return; }` after the conditional that assigned it in some branches
// only, #1436). `temp`: a temporary a `let` extends through a branch
// (#1397), which a branch makes rather than assigns.
pub fn event_dot_branch_merge_maybe_init_unchanged(my_name: &String, temp: bool) -> String {
    let name = styled_name_html(my_name);
    if temp {
        format!("{} may not exist here, as before the branches: none of the branches that get here makes it", name)
    } else {
        format!("{} may have no value here, as before the branches: none of the branches that get here assigns it", name)
    }
}

// At the end of a loop, for a variable declared outside it that a
// branch inside moved before a `break` out of the loop. `definite`:
// every way out of the loop is such a `break`.
// `labeled_block`: the same at the end of a labeled block (`'a: { …
// break 'a; … }`). `carried`: a `break` before the move moves it itself
// (`break s`, #1504).
pub fn event_dot_loop_partial_move(my_name: &str) -> String {
    let name = styled_name_html(my_name);
    format!("Part of {name} may have been moved out, so {name} can't be used as a whole after the loop")
}

pub fn event_dot_loop_exit_move(my_name: &String, definite: bool, labeled_block: bool, carried: bool, only_breaks: bool) -> String {
    let name = styled_name_html(my_name);
    let brk = styled_name_html(&"break".to_owned());
    let what = if labeled_block { "block" } else { "loop" };
    if definite && !labeled_block && !only_breaks {
        format!("{name} was moved on every path that reaches the code after the loop, so {name} can't be used there")
    } else if definite && carried {
        let end = if labeled_block { format!(", and its end comes after {} is moved", name) } else { String::new() };
        format!(
            "{0} is moved by the time the {2} ends: each {1} out of it either comes after {0} is moved or moves {0} itself{3}, \
             so {0} can't be used after the {2}",
            name, brk, what, end
        )
    } else if definite && labeled_block {
        // A labeled block also ends by reaching its end (#1286).
        format!(
            "{0} was moved before the block ended: every {1} out of the block comes after {0} is moved, \
             and so does the block's end, so {0} can't be used after the block",
            name, brk
        )
    } else if definite {
        format!(
            "{0} was moved before the {2} ended: the only way out of the {2} is a {1} that comes after {0} is moved, so {0} can't be used after the {2}",
            name, brk, what
        )
    } else {
        format!(
            "{0} may have been moved: the {2} can end through a {1} that comes after {0} is moved, so {0} can't be used after the {2}",
            name, brk, what
        )
    }
}

pub fn event_dot_runtime_block_move(name: &str) -> String {
    let name = styled_name_html(name);
    format!("{name} was consumed on every path that completes the block at runtime. The borrow checker rejects uses of {name} after the block")
}

// At the end of a labeled block (#1286), for a variable declared before
// it that the code on the way to the block's end moves, after a `break`
// out of the block that skips that code: `'a: { if c { break 'a 1; }
// drop(s); 2 }`. Which way the block ended decides whether s still holds
// its value after it.
pub fn event_dot_block_break_skips_move(my_name: &String) -> String {
    format!(
        "{0} may have been moved: the block can end through a {1} that comes before {0} is moved, \
         or by reaching its end after {0} is moved, so {0} can't be used after the block",
        styled_name_html(my_name),
        styled_name_html(&"break".to_owned())
    )
}

// At the end of a bare `loop` (#1000), for a variable declared before
// it that owns a value at every `break` out of it, although the body
// may leave it moved where it goes round again: `loop { s = …; if c {
// break; } drop(s); }`. Only a `break` reaches the code after the
// loop. `reassigned`: every `break` comes after the body gives it a
// new value. `value`: a value with nothing to drop is a "value", not
// a "resource" (#484).
pub fn event_dot_loop_exit_kept(my_name: &String, reassigned: bool, value: bool) -> String {
    let name = styled_name_html(my_name);
    let brk = styled_name_html(&"break".to_owned());
    let what = if value { "value" } else { "resource" };
    if reassigned {
        format!(
            "{0} owns a {2} here: the code after the loop is reached only through a {1}, and every {1} comes after {0} gets a new {2}",
            name, brk, what
        )
    } else {
        format!(
            "{0} owns a {2} here: the code after the loop is reached only through a {1}, and {0} owns one at every {1}",
            name, brk, what
        )
    }
}

// At the start of a loop's body, for a variable that holds its value
// where the loop starts but that the body may leave moved where it
// comes back round (#992): `loop { if n >= k { break; } s = …;
// drop(s); }`. The body is drawn once, for every time round (#853), so
// the first time round s still holds its value here, a later one it
// may not. rustc rejects a use before s gets a new value ("value moved
// here, in previous iteration of loop").
pub fn event_dot_loop_head_maybe_moved(my_name: &String) -> String {
    format!(
        "{0} may have been moved: the loop can come back here after {0} is moved further down, so {0} can't be used until it gets a new value",
        styled_name_html(my_name)
    )
}

// At the start of a loop's body, for a variable the loop is entered
// without (moved, or not yet assigned) and that the body gives a value on
// its way round: `drop(s); loop { if n >= k { break; } s = …; }`. The
// first time round s has no value here, a later one it may; rustc rejects
// a use before s gets a new value.
pub fn event_dot_loop_head_maybe_given(my_name: &String) -> String {
    format!(
        "{0} may have no value here: the loop starts without one, and only a time round that gives {0} a value further down comes back here holding it, so {0} can't be used until it gets a new value",
        styled_name_html(my_name)
    )
}

// At the end of a `while` / `for` loop, for such a variable: the loop
// can end (its condition false, its iterator done) after a time round
// that left it moved (#992).
pub fn event_dot_loop_round_maybe_moved(my_name: &String) -> String {
    format!(
        "{0} may have been moved: the loop can end after a time round that left {0} moved, so {0} can't be used after the loop",
        styled_name_html(my_name)
    )
}

// A reassignment in a loop body whose start has `s` maybe-moved
// (`event_dot_loop_head_maybe_moved`) with nothing in between that
// reaches it (#992): the first time round s holds its value; a later
// time round it does unless the one before left it moved.
pub fn event_dot_owner_drop_at_reassign_loop_head(my_name: &String, note: &str) -> String {
    let (holds, rest) = split_drop_note(note);
    format!(
        "{0} acquires ownership of a new resource. Its previous resource{1} is dropped{2} here only if \
         {0} still holds it (Rust tracks this with a runtime drop flag): it does the first time round \
         the loop, but not if the previous time round left {0} moved.",
        styled_name_html(my_name), holds, rest
    )
}

// What failed: "the condition" of an `if`, or "the guard on line N"
// of a `match` arm (#247).
fn fail_subject(path: FailPath) -> String {
    match path {
        FailPath::Guard(line) => format!("the guard on line {}", line),
        FailPath::Else | FailPath::NoElse => "the condition".to_owned(),
    }
}

// At the start of the `else` branch of an `if` whose let-chain
// condition moves the variable in one part and can still be false in a
// later one (`if let Some(a) = x && a.len() > 5`, #281): on that path
// the else branch runs after the move (rustc: "borrow of partially
// moved value"). `definite`: every way into the else branch passes the
// move (the parts before it can't fail). `path`: the else branch, the
// path where the body is skipped (no `else`), or a later arm of a
// `match` whose guard moved it (#247). `to`: where the condition
// moves it; `dropped`: those of them (the chain's own bindings) that
// are dropped when the condition fails, with what they hold.
pub fn event_dot_chain_fail_move(
    my_name: &String,
    definite: bool,
    to: &[String],
    dropped: &[String],
    path: FailPath,
    how: &ChainFailHow,
) -> String {
    match how {
        ChainFailHow::AssignNoValue { .. } | ChainFailHow::MoveThenAssign { .. } =>
            return chain_fail_new_value(my_name, path, how),
        ChainFailHow::AssignThenMove { .. } => {
            let mut out = chain_fail_assign_then_move(my_name, path, how);
            out.push_str(&cond_fail_dropped(dropped, if matches!(path, FailPath::Guard(_)) { "guard" } else { "condition" }));
            return out;
        }
        _ => {}
    }
    let (name, moves, act) = cond_move_parts(my_name, to, how, &fail_subject(path));
    let if_kw = styled_name_html(&"if".to_owned());
    let mut out = match (definite, path) {
        // A guard (#247): never definite, since a later arm can also be
        // reached when this arm's pattern doesn't match.
        (_, FailPath::Guard(_)) => format!(
            "{0} may have been moved: when {1} and then turns out false, matching goes on with the \
             next pattern after that {2}, so {0} can't be used here (the borrow checker counts every \
             later arm as one that may run after a failed guard)",
            name, moves, act),
        (false, FailPath::Else) => format!(
            "{0} may have been moved: when {1} and then turns out false, the else branch runs \
             after that {2}, so {0} can't be used here",
            name, moves, act),
        (true, FailPath::Else) => format!(
            "{0} was moved: {1} before it can turn out false, so the else branch runs after that \
             {2}, and {0} can't be used here",
            name, moves, act),
        (false, FailPath::NoElse) => format!(
            "{0} may have been moved: when {1} and then turns out false, the body is skipped but \
             the {2} has happened, so {0} can't be used after the {3}",
            name, moves, act, if_kw),
        (true, FailPath::NoElse) => format!(
            "{0} was moved: {1} before it can turn out false, so the {2} has happened even when \
             the body is skipped, and {0} can't be used after the {3}",
            name, moves, act, if_kw),
    };
    let what = if matches!(path, FailPath::Guard(_)) { "guard" } else { "condition" };
    // That temporary is dropped when the condition fails, with what the
    // pattern didn't take out of it: all of it if the pattern didn't
    // match (#949).
    if let ChainFailHow::Literal(tuple) = how {
        let tmp = temporary_tuple(tuple);
        if to.is_empty() {
            return format!("{out}. When the {what} fails, {tmp} is dropped, and with it {name}'s resource.");
        }
        out.push_str(&format!(". If the pattern doesn't match, {tmp} is dropped, and with it {name}'s resource"));
        if dropped.is_empty() {
            out.push('.');
            return out;
        }
        let plural = dropped.len() > 1;
        let fmt: Vec<String> = dropped.iter().map(|n| styled_name_html(n)).collect();
        let names = match fmt.len() {
            1 => fmt.concat(),
            n => format!("{} and {}", fmt[..n - 1].join(", "), fmt[n - 1]),
        };
        out.push_str(&format!(
            "; if it matches and the {} fails after that, {} {} out of scope and {} {} dropped.",
            what,
            names,
            if plural { "go" } else { "goes" },
            if plural { "their resources" } else { "its resource" },
            if plural { "are" } else { "is" },
        ));
        return out;
    }
    out.push_str(&cond_fail_dropped(dropped, what));
    out
}

// "a", "a and b", "a, b and c", each styled.
fn names_and(names: &[String]) -> String {
    let fmt: Vec<String> = names.iter().map(|n| styled_name_html(n)).collect();
    match fmt.len() {
        0 | 1 => fmt.concat(),
        n => format!("{} and {}", fmt[..n - 1].join(", "), fmt[n - 1]),
    }
}

// At the start of the `else` branch (`path`: or the path that skips the
// body, or a later arm after a failed guard) of an `if` whose let-chain
// condition gives the variable a new value before a part that can still
// fail, when on that path it may hold the new value or nothing (#603):
// it held none before the condition (`drop(z); if let Some(a) = y && {
// z = a; … }`), or the condition moved it first (`take(z) && { z = a;
// true }`). rustc rejects a use there (E0382), and a drop flag decides
// what is dropped at the scope end.
fn chain_fail_new_value(my_name: &String, path: FailPath, how: &ChainFailHow) -> String {
    let name = styled_name_html(my_name);
    let (subj, short) = match path {
        FailPath::Guard(_) => (fail_subject(path), "the guard"),
        _ => (fail_subject(path), "the condition"),
    };
    let (before, act, old) = match how {
        ChainFailHow::AssignNoValue { before } => {
            let before = match before {
                NoValueBefore::Moved(Some(line)) => format!("{0} held no value before {1} (it was moved on line {2}); ", name, subj, line),
                NoValueBefore::Moved(None) => format!("{0} held no value before {1}; ", name, subj),
                NoValueBefore::MovedByCondition(_) => format!("{0} held no value once the first part of {1} moved it; ", name, subj),
                NoValueBefore::Maybe => format!("{0} may have held no value before {1} (a branch above may have moved it); ", name, subj),
            };
            (before, format!("{} assigns to {}", short, name),
             matches!(how, ChainFailHow::AssignNoValue { before: NoValueBefore::Maybe }))
        }
        ChainFailHow::MoveThenAssign { old, to } => {
            let moves = if to.is_empty() { format!("{} moves {}", subj, name) } else { format!("{} moves {} to {}", subj, name, names_and(to)) };
            (String::new(), format!("{}, then assigns to {}", moves, name), *old)
        }
        _ => unreachable!("chain_fail_new_value of a move"),
    };
    let holds = if old {
        format!("{} holds its previous value, the new one, or nothing", name)
    } else {
        format!("{} holds the new value or nothing", name)
    };
    let runs = match path {
        FailPath::Guard(_) => "matching goes on with the later arms after that assignment, so here".to_owned(),
        FailPath::Else => "the else branch runs after that assignment, so here".to_owned(),
        FailPath::NoElse => format!(
            "the body is skipped but the assignment has happened, so after the {}", styled_name_html(&"if".to_owned())),
    };
    let and = if before.is_empty() { "and" } else { "and then" };
    let why = if matches!(path, FailPath::Guard(_)) {
        " (the borrow checker counts every later arm as one that may run after a failed guard)"
    } else {
        ""
    };
    format!(
        "{0} may have been assigned a new value: {1}when {2} {3} turns out false, {4} {5}, and can't be used until it's assigned again{6}",
        name, before, act, and, runs, holds, why
    )
}

// After a let-chain condition (or a match guard) that may have given
// the variable a new value when it held none, or after moving it (#603,
// `ChainFailHow::may_hold_new`): it holds that value or nothing, so the
// drop flag decides "only if it still holds it", not whether something
// above moved it (it was moved, and may have been given a new value
// since). Its scope end:
pub fn event_dot_go_out_of_scope_chain_new_value(my_name: &String, note: &str) -> String {
    let (holds, rest) = split_drop_note(note);
    format!(
        "{0} goes out of scope. Its resource{1} is dropped{2} here only if {0} still holds it \
         (Rust tracks this with a runtime drop flag).",
        styled_name_html(my_name), holds, rest
    )
}

// The join of the conditional whose condition it was (`kw`: "if" or
// "match"). `value`: what it holds has nothing to drop. `mutable`: it
// can be assigned again. `reassigned`: it is, before its scope ends.
pub fn event_dot_branch_merge_chain_new_value(my_name: &String, kw: &str, value: bool, mutable: bool, reassigned: Option<bool>, note: &str) -> String {
    let name = styled_name_html(my_name);
    let kw = styled_name_html(&kw.to_owned());
    let mut out = format!(
        "{0} may have no value after the {1}, so it can't be used after the {1}{2}.",
        name, kw, if mutable { " (until it's assigned again)" } else { "" });
    if !value {
        let (holds, rest) = split_drop_note(note);
        out.push_str(&format!(
            " If it has one, its resource{0} is dropped{1} {2}.",
            holds, rest, drop_time(&name, reassigned)));
    }
    out
}

// `event_dot_chain_fail_move` when the condition gives the variable a
// new value and then moves it (#603): `{ z = a; true } && take(z)`. On
// the failing path it holds its previous value (an earlier part
// failed) or nothing (a part after the move failed): the maybe-moved
// state, in one sentence for both.
fn chain_fail_assign_then_move(my_name: &String, path: FailPath, how: &ChainFailHow) -> String {
    let ChainFailHow::AssignThenMove { place, drops_old, to } = how else {
        unreachable!("chain_fail_assign_then_move of another effect");
    };
    let name = styled_name_html(my_name);
    let target = styled_name_html(place.as_ref().unwrap_or(my_name));
    let cond = fail_subject(path);
    let dropping = if *drops_old { " (dropping its previous one)" } else { "" };
    let moves = if to.is_empty() { format!("moves {}", name) } else { format!("moves {} to {}", name, names_and(to)) };
    let when = format!("when {} assigns {} a new value{}, then {} and turns out false", cond, target, dropping, moves);
    match path {
        FailPath::Guard(_) => format!(
            "{0} may have been moved: {1}, matching goes on with the next pattern after that move, so {0} \
             can't be used here (the borrow checker counts every later arm as one that may run after a \
             failed guard)",
            name, when),
        FailPath::Else => format!(
            "{0} may have been moved: {1}, the else branch runs after that move, so {0} can't be used here",
            name, when),
        FailPath::NoElse => format!(
            "{0} may have been moved: {1}, the body is skipped but the move has happened, so {0} can't be \
             used after the {2}",
            name, when, styled_name_html(&"if".to_owned())),
    }
}

// Where a `while` loop ends, when its condition moves the variable
// before it can turn out false (#968): the loop ends after that move.
// `definite`: every way the condition can turn out false passes the
// move. `to`, `dropped`, `how`: as for `event_dot_chain_fail_move`.
pub fn event_dot_while_cond_move(
    my_name: &String,
    definite: bool,
    to: &[String],
    dropped: &[String],
    how: &ChainFailHow,
) -> String {
    let (name, moves, act) = cond_move_parts(my_name, to, how, "the condition");
    let while_kw = styled_name_html(&"while".to_owned());
    let mut out = if definite {
        format!(
            "{0} was moved before the loop ended: {1} before it can turn out false, so the {3} \
             loop ends after that {2}, and {0} can't be used after the loop",
            name, moves, act, while_kw)
    } else {
        format!(
            "{0} may have been moved: when {1} and then turns out false, the {3} loop ends after \
             that {2}, so {0} can't be used after the loop",
            name, moves, act, while_kw)
    };
    out.push_str(&cond_fail_dropped(dropped, "condition"));
    out
}

// What a condition does to the variable (`event_dot_chain_fail_move`,
// `event_dot_while_cond_move`): the name of what it moves (the
// variable, or for `take(*b)` the place `*b`, #579), how it says so,
// and what to call that act. `cond`: what moves it, "the condition" or
// "the guard on line N" (`fail_subject`, #247).
fn cond_move_parts(my_name: &String, to: &[String], how: &ChainFailHow, cond: &str) -> (String, String, &'static str) {
    fn join(names: &[String]) -> String {
        let fmt: Vec<String> = names.iter().map(|n| styled_name_html(n)).collect();
        match fmt.len() {
            0 | 1 => fmt.concat(),
            n => format!("{} and {}", fmt[..n - 1].join(", "), fmt[n - 1]),
        }
    }
    let name = match how {
        ChainFailHow::Out(place) => styled_name_html(place),
        ChainFailHow::Payload(place) => place.clone(),
        _ => styled_name_html(my_name),
    };
    // A call of an FnOnce closure moves it into the call (#579).
    let (moves, act) = match how {
        ChainFailHow::Call => (format!(
            "{} calls {} (it can only be called once, so the call moves it)", cond, name), "call"),
        // Into the temporary of a literal scrutinee that the pattern
        // may not match (#949).
        ChainFailHow::Literal(tuple) => (format!("{} moves {} into {}", cond, name, temporary_tuple(tuple)), "move"),
        _ if to.is_empty() => (format!("{} moves {}", cond, name), "move"),
        _ => (format!("{} moves {} to {}", cond, name, join(to)), "move"),
    };
    (name, moves, act)
}

// The condition's bindings that took the moved value and are dropped
// when it fails (#281). `what`: "condition", or "guard" (#247).
fn cond_fail_dropped(dropped: &[String], what: &str) -> String {
    if dropped.is_empty() {
        return String::new();
    }
    let plural = dropped.len() > 1;
    let fmt: Vec<String> = dropped.iter().map(|n| styled_name_html(n)).collect();
    let names = match fmt.len() {
        1 => fmt.concat(),
        n => format!("{} and {}", fmt[..n - 1].join(", "), fmt[n - 1]),
    };
    format!(
        ". When the {} fails after that move, {} {} out of scope and {} {} dropped.",
        what,
        names,
        if plural { "go" } else { "goes" },
        if plural { "their resources" } else { "its resource" },
        if plural { "are" } else { "is" },
    )
}

// "t.0 or t.1", "t.0, t.1 or t.2": the places an or-pattern binds a
// name from (#533).
pub(crate) fn or_list(sources: &[String]) -> String {
    let names: Vec<String> = sources.iter().map(|n| styled_name_html(n)).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} or {}", init.join(", "), last),
    }
}

// The binding can take a field, its enclosing aggregate, or an element
// of the tuple temporary. Only describe a sibling or a retained field
// when a successful MIR alternative supplies that outcome.
pub fn event_dot_or_alt_move(my_name: &str, into: &String, sources: &[String], tuple: Option<&str>, part_of: Option<&(String, String)>, value: bool, others: &crate::facts::OtherBindings) -> String {
    let me = styled_name_html(my_name);
    let dest = styled_name_html(into);
    let (bound, bound_from) = match part_of {
        Some((x, p)) => (styled_name_html(x), styled_name_html(p)),
        None => (dest.clone(), me.clone()),
    };
    let temp = tuple.map(|t| temporary_tuple(&t.to_owned()));
    if sources.len() == 1 {
        if let Some(temp) = temp {
            if part_of.is_some() {
                return format!("{me} travels with {bound_from} when it moves out of {temp} into {bound}, becoming {dest}.");
            }
            return format!("{me}'s {} moves out of {temp} into {dest} when the pattern matches.", held(value));
        }
        return format!("{me} moves into {dest} when the pattern matches.");
    }
    let binding = format!("{bound} is bound from {}, whichever alternative of the pattern matches.", or_list(sources));
    if let (Some(t), Some(temp)) = (tuple, &temp) {
        if !others.moves.is_empty() && others.moves.iter().all(|(from, _)| from == my_name) {
            let takers: Vec<_> = others.moves.iter().map(|(_, into)| into.clone()).collect();
            let left = if others.retained { format!(" or stay in the {} until it is dropped", tuple_noun(t)) } else { String::new() };
            return format!("{binding} In {temp}, {me}'s {} can move into {dest} or {}{left}.", held(value), or_list(&takers));
        }
    }
    let out_of = temp.as_ref().map_or(String::new(), |t| format!(" out of {t}"));
    let mut title = format!("{binding} If it's the alternative that binds {bound} from {bound_from}, {me}'s {} is moved{out_of} into {dest} here", held(value));
    if !others.moves.is_empty() {
        let destinations: Vec<_> = others.moves.iter().map(|(from, to)| format!("{} into {}", styled_name_html(from), styled_name_html(to))).collect();
        title.push_str(&format!("; a different alternative can move {}", destinations.join(" or ")));
        if others.retained {
            if let Some(t) = tuple {
                title.push_str(&format!(" or leave it in the {} until it is dropped", tuple_noun(t)));
            } else if value {
                title.push_str(&format!(" or leave {me} holding its value"));
            } else {
                title.push_str(&format!(" or leave {me} in place. If it still holds that resource at scope end, it is dropped then (Rust tracks this with a runtime drop flag)"));
            }
        }
    } else if others.unpictured_move {
        title.push_str("; a sibling binding can also take a value from this place");
        if others.retained {
            title.push_str(" and another alternative leaves it in place");
        }
    } else if others.retained {
        if let Some(t) = tuple {
            return format!("{title}; otherwise it stays in the {}", tuple_noun(t));
        } else if value {
            title.push_str(&format!("; otherwise {me} still holds it"));
        } else {
            title.push_str(&format!("; otherwise {me} still owns it (Rust tracks this with a runtime drop flag)"));
        }
    }
    title.push('.');
    title
}

// An or-pattern arm (`(ref x, _) | (_, ref x) =>`) binds the reference
// `into` from a different place in each alternative, and `my_name` is
// one of them (#565). Only the alternative that matches borrows its
// place, but which one that is is decided at run time, so the borrow
// checker treats every one of them as borrowed while `into` is live.
pub fn event_dot_or_alt_lend(my_name: &String, into: &String, sources: &[String], mutable: bool, holds_value: bool) -> String {
    let me = styled_name_html(my_name);
    let x = styled_name_html(into);
    let while_live = if mutable {
        format!("{} can't be used while {}'s borrow is live", me, x)
    } else {
        format!("{} is read-only while {}'s borrow is live", me, x)
    };
    format!(
        "{1} borrows {2}, whichever alternative of the pattern matches. If it's the alternative that binds \
         {1} from {0}, {0}'s {3} is {4} borrowed by {1} here. Which alternative matches is decided at run \
         time, so the borrow checker treats {0} as borrowed either way: {5}.",
        me, x, or_list(sources), held(holds_value), if mutable { "mutably" } else { "immutably" }, while_live
    )
}

pub fn event_dot_single_pattern_lend(place: &str, binding: &str, source: &str, mutable: bool, end: bool) -> String {
    let me = styled_name_html(place);
    let x = styled_name_html(binding);
    if end { return format!("{x}'s borrow ends here. The borrow checker releases its restriction on {me}."); }
    let kind = if mutable { "mutably" } else { "immutably" };
    let restriction = if mutable { "can't be used" } else { "is read-only" };
    format!("{x} {kind} borrows {}. The borrow checker also checks the unreachable pattern path, so {me} {restriction} while the borrow is live.", styled_name_html(source))
}

// The end of the borrow `event_dot_or_alt_lend` started (#565).
pub fn event_dot_or_alt_reacquire(my_name: &String, into: &String, mutable: bool, holds_value: bool) -> String {
    format!(
        "{1}'s borrow ends here, so {0}'s {2} is no longer {3} borrowed (the borrow checker counted it as \
         borrowed whichever alternative of the pattern matched)",
        styled_name_html(my_name), styled_name_html(into), held(holds_value), if mutable { "mutably" } else { "immutably" }
    )
}

// The reference's own dot where `event_dot_or_alt_lend`'s borrow starts
// (#565).
pub fn event_dot_or_alt_borrow(my_name: &String, sources: &[String], mutable: bool) -> String {
    if let [one] = sources { return format!("{} {} borrows {}", styled_name_html(my_name), if mutable { "mutably" } else { "immutably" }, styled_name_html(one)); }
    format!(
        "{0} {1} borrows {2}, whichever alternative of the pattern matches",
        styled_name_html(my_name), if mutable { "mutably" } else { "immutably" }, or_list(sources)
    )
}

// Line segment of a place while the borrow `event_dot_or_alt_lend`
// started is live (#565).
pub fn state_or_alt_lent(my_name: &String, into: &String, mutable: bool, holds_value: bool) -> String {
    let me = styled_name_html(my_name);
    let x = styled_name_html(into);
    if mutable {
        format!(
            "{0}'s {2} is mutably borrowed by {1} if the alternative that binds {1} from {0} matched; \
             either way, {0} can't be used until {1}'s borrow ends",
            me, x, held(holds_value)
        )
    } else {
        format!(
            "{0}'s {2} is immutably borrowed by {1} if the alternative that binds {1} from {0} matched; \
             either way, {0} is read-only until {1}'s borrow ends",
            me, x, held(holds_value)
        )
    }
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

// Where `r` may point on the failing path: "to s or to t", "into v or
// to t" (a lender reached through a call's result, which points into
// it, #1068), "to s, into a or into b". `sources`: the new reference's
// lenders, then the old one's (see `ChainRef`).
fn chain_ref_alts(sources: &[String], chain: &ChainRef) -> String {
    let mut items: Vec<String> = sources.iter().enumerate().map(|(i, n)| {
        let into = if i < chain.new { chain.new_via_call } else { chain.old_via_call };
        format!("{} {}", if into { "into" } else { "to" }, styled_name_html(n))
    }).collect();
    // The old reference's data with no column (#1068).
    let what = match &chain.old_static {
        Some(StaticLender::Literal { noun }) => Some(format!("a {}", noun)),
        Some(StaticLender::Static(n)) => Some(format!("the static {}", styled_name_html(n))),
        Some(StaticLender::PointeeOfStatic(n)) => Some(format!("what the static {} points to", styled_name_html(n))),
        Some(StaticLender::PointeeOfConst(n)) => Some(format!("what the constant {} points to", styled_name_html(n))),
        Some(StaticLender::PromotedConst(n)) => Some(format!("the constant {}", styled_name_html(n))),
        _ => None,
    };
    items.extend(what.map(|w| format!("to {}", w)));
    match items.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} or {}", init.join(", "), last),
    }
}

// The reference's dot where that starts.
pub fn event_dot_chain_ref_borrow(my_name: &String, sources: &[String], chain: &ChainRef) -> String {
    let r = styled_name_html(my_name);
    let alts = chain_ref_alts(sources, chain);
    let assigns = format!("{} assigns {} to {}", fail_subject(chain.path), styled_name_html(&chain.rhs), r);
    match chain.path {
        FailPath::Guard(_) => format!(
            "{0} may have been assigned a new reference: when {1} and then turns out false, matching goes on \
             with the later arms after that assignment, so here {0} points {2} (the borrow \
             checker counts every later arm as one that may run after a failed guard)",
            r, assigns, alts),
        FailPath::Else => format!(
            "{0} may have been assigned a new reference: when {1} and then turns out false, the else branch \
             runs after that assignment, so here {0} points {2}",
            r, assigns, alts),
        FailPath::NoElse => format!(
            "{0} may have been assigned a new reference: when {1} and then turns out false, the body is \
             skipped but the assignment has happened, so after the {3} {0} points {2}",
            r, assigns, alts, styled_name_html(&"if".to_owned())),
    }
}

// The dot of `s` or `t` (`my_name`) where that starts, adapted from
// `event_dot_or_alt_lend`.
pub fn event_dot_chain_ref_lend(my_name: &String, into: &String, sources: &[String], mutable: bool, holds_value: bool, chain: &ChainRef) -> String {
    let me = styled_name_html(my_name);
    let r = styled_name_html(into);
    let alts = chain_ref_alts(sources, chain);
    let rhs = styled_name_html(&chain.rhs);
    let cond = fail_subject(chain.path);
    let how = if mutable { "mutably" } else { "immutably" };
    let is_new = sources.iter().position(|n| n == my_name).is_some_and(|i| i < chain.new);
    let when = if is_new {
        format!("If {} assigned {} to {} before turning out false, {}'s {} is {} borrowed by {} here.",
            cond, rhs, r, me, held(holds_value), how, r)
    } else if matches!(chain.path, FailPath::Guard(_)) {
        format!("If {} turned out false before assigning {} to {}, or didn't run (its arm's pattern didn't match), \
                 {}'s {} is still {} borrowed by {} here.", cond, rhs, r, me, held(holds_value), how, r)
    } else {
        format!("If {} turned out false before assigning {} to {}, {}'s {} is still {} borrowed by {} here.",
            cond, rhs, r, me, held(holds_value), how, r)
    };
    let while_live = if mutable {
        format!("{} can't be used while {}'s borrow is live", me, r)
    } else {
        format!("{} is read-only while {}'s borrow is live", me, r)
    };
    format!(
        "{0} points {1} here. {2} Which one {0} points to is decided at run time, so the borrow \
         checker treats {3} as borrowed either way: {4}.",
        r, alts, when, me, while_live)
}

// The end of that borrow, on `s`'s or `t`'s column.
pub fn event_dot_chain_ref_reacquire(my_name: &String, into: &String, mutable: bool, holds_value: bool, chain: &ChainRef) -> String {
    format!(
        "{1}'s borrow ends here, so {0}'s {2} is no longer {3} borrowed (the borrow checker counted it as \
         borrowed whether or not {4} had assigned {5} to {1})",
        styled_name_html(my_name), styled_name_html(into), held(holds_value),
        if mutable { "mutably" } else { "immutably" }, fail_subject(chain.path), styled_name_html(&chain.rhs))
}

// A segment of `s` or `t` while that borrow is live.
pub fn state_chain_ref_lent(my_name: &String, into: &String, sources: &[String], chain: &ChainRef, mutable: bool, holds_value: bool) -> String {
    let me = styled_name_html(my_name);
    let r = styled_name_html(into);
    format!(
        "{0}'s {1} may be {2} borrowed by {3} ({3} points {4}); either way, {0} {5} until {3}'s borrow ends",
        me, held(holds_value), if mutable { "mutably" } else { "immutably" }, r,
        chain_ref_alts(sources, chain),
        if mutable { "can't be used" } else { "is read-only" })
}

// At the start of the `else` branch (`path`: or the path that skips the
// body, or a later arm after a failed guard, #248) of an `if` whose
// let-chain condition lends the variable in a part
// before one that can still be false (#688): `if let Some(a) = &x && let
// Some(b) = y.take()` lends `y` to `take`, and `x` to `a`. The borrows
// have ended by the time the else branch runs: a call's when it returns,
// a binding's when the failed condition ends its scope. `definite`: as
// for event_dot_chain_fail_move. `is_ref`: the variable is a reference,
// and it's the resource it points to that is lent (a value when
// `pointee_value`, #1163).
pub fn event_dot_chain_fail_use(
    my_name: &String,
    uses: &[ChainUse],
    definite: bool,
    path: FailPath,
    is_ref: bool,
    pointee_value: bool,
) -> String {
    fn join(names: &[String]) -> String {
        let fmt: Vec<String> = names.iter().map(|n| styled_name_html(n)).collect();
        match fmt.len() {
            0 | 1 => fmt.concat(),
            n => format!("{} and {}", fmt[..n - 1].join(", "), fmt[n - 1]),
        }
    }
    let name = styled_name_html(my_name);
    let (what, obj) = if is_ref {
        (format!("the {} {} points to", held(pointee_value), name), "it".to_owned())
    } else {
        (name.clone(), name.clone())
    };
    let kind = if uses.iter().all(|u| u.mutable) {
        "mutably "
    } else if uses.iter().all(|u| !u.mutable) {
        "immutably "
    } else {
        ""
    };
    let cond = fail_subject(path);
    let then = match path {
        FailPath::NoElse => "the body is skipped",
        FailPath::Else => "the else branch runs",
        FailPath::Guard(_) => "matching goes on with the next pattern",
    };
    let mut out = if uses.iter().any(|u| u.call_receiver) {
        // The receiver and other uses may occur on different iterations of
        // a guard or on disjoint paths through its condition.
        let mut descriptions = Vec::new();
        for u in uses {
            let kind = if u.mutable { "mutably" } else { "by shared reference" };
            let to = styled_name_html(&u.to);
            let use_ = if u.call_receiver {
                let borrow = if u.mutable { "mutable" } else { "shared" };
                format!("{what} may have been borrowed for this call. The call takes a {borrow} reference as its receiver")
            } else if u.binding {
                if u.definite {
                    format!("{to} borrows {obj} {kind}, and {to} goes out of scope when {cond} turns out false")
                } else {
                    format!("If {to} was bound, it borrowed {obj} {kind} and goes out of scope when {cond} turns out false")
                }
            } else if u.to.is_empty() {
                format!("{what} may have been borrowed {kind}")
            } else {
                format!("{to} may have received a borrow of {obj} {kind}")
            };
            descriptions.push(use_);
        }
        format!("{}. When {cond} turns out false, {then}", descriptions.join(". "))
    } else {
        let named: Vec<String> = uses.iter().filter(|u| !u.to.is_empty()).map(|u| u.to.clone()).collect();
        let lends = if named.is_empty() {
            format!("{cond} borrows {obj}")
        } else {
            format!("{cond} lends {obj} to {}", join(&named))
        };
        let bound: Vec<String> = uses.iter().filter(|u| u.binding && !u.to.is_empty()).map(|u| u.to.clone()).collect();
        let gos = match bound.len() {
            0 => String::new(),
            1 => format!("{} goes out of scope, and ", join(&bound)),
            _ => format!("{} go out of scope, and ", join(&bound)),
        };
        if definite {
            format!("{what} was {kind}borrowed: {lends} before it can turn out false; when it does, {gos}{then}")
        } else {
            format!("{what} may have been {kind}borrowed: when {lends} and then turns out false, {gos}{then}")
        }
    };
    // A mutable borrow can have changed it on the way.
    let by: Vec<String> = uses.iter().filter(|u| u.changes && !u.binding && !u.to.is_empty())
        .map(|u| format!("by {}", styled_name_html(&u.to))).collect();
    let through: Vec<String> = uses.iter().filter(|u| u.changes && u.binding && !u.to.is_empty())
        .map(|u| format!("through {}", styled_name_html(&u.to))).collect();
    let agents: Vec<String> = by.into_iter().chain(through).collect();
    if !agents.is_empty() {
        out.push_str(&format!(". By then, {} may have been changed {}.", what, agents.join(" or ")));
    }
    out
}

// At the start of the `else` branch of an `if` whose let-chain
// condition assigns the variable a new value in one part and can still
// be false in a later one (`if let Some(a) = y && { z = a; z > 0 }`,
// #579): the assignment lasts, so on that path the variable holds its
// new value, and on the paths where the condition failed before the
// assignment its old one. `drops_old`: the assignment drops the old
// value (`rc`: what that drop does for an Rc). `path`: the else branch,
// the path where the body is skipped (no `else`), or a later arm of a
// `match` whose guard assigned it (#247).
pub fn event_dot_chain_fail_assign(
    my_name: &String,
    drops_old: bool,
    rc: Option<RcDrop>,
    path: FailPath,
) -> String {
    let name = styled_name_html(my_name);
    let what = if drops_old { "resource" } else { "value" };
    let mut out = if let FailPath::Guard(line) = path {
        format!(
            "{0} may have been assigned a new {1}: when the guard on line {2} assigns to {0} and \
             then turns out false, matching goes on with the later arms after that assignment, so \
             here {0} holds either its previous {1} or the new one.",
            name, what, line)
    } else if path == FailPath::NoElse {
        format!(
            "{0} may have been assigned a new {1}: when the condition assigns to {0} and then \
             turns out false, the body is skipped but the assignment has happened, so after the \
             {2} {0} holds either its previous {1} or the new one.",
            name, what, styled_name_html(&"if".to_owned()))
    } else {
        format!(
            "{0} may have been assigned a new {1}: when the condition assigns to {0} and then \
             turns out false, the else branch runs after that assignment, so here {0} holds \
             either its previous {1} or the new one.",
            name, what)
    };
    if drops_old {
        out.push_str(&format!(
            " When the assignment runs, it drops {}'s previous resource{}.",
            name, rc_drop_note(rc)));
    }
    out
}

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

/// Appended to the receiver's dot: it got the value of one `break`,
/// whichever ran.
pub fn break_alt_receiver_suffix() -> String {
    format!(" (from whichever {} ended the loop)", styled_name_html(&"break".to_owned()))
}

/// break_alt_receiver_suffix for `alt`'s construct: a labeled block can
/// also end at its last expression (#1134).
pub fn break_alt_receiver_suffix_for(alt: &crate::svg_generator::data::BreakAlt) -> String {
    match alt.runtime {
        AltRuntime::Selected => return format!(" (from {})", alt_how(alt)),
        AltRuntime::Skipped => return String::new(),
        AltRuntime::Possible => {}
    }
    match alt.end {
        crate::svg_generator::data::AltEnd::Loop => break_alt_receiver_suffix(),
        _ => break_alt_block_receiver_suffix(),
    }
}

fn break_alt_block_receiver_suffix() -> String {
    format!(" (from whichever {} or last expression ended the block)", styled_name_html(&"break".to_owned()))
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

/// The source's dot when a `break` moves it into the receiver (see
/// BreakAlt for `alt`). `what`: "resource", "value", or "reference" (a
/// `&mut` moved), what moves out of it. A variable declared inside the
/// loop goes out of scope with it anyway, so it is only said where it
/// went.
pub fn event_dot_break_alt_move(my_name: &String, to: &String, alt: &crate::svg_generator::data::BreakAlt, what: &str) -> String {
    let name = styled_name_html(my_name);
    let to = styled_name_html(to);
    let (noun, how) = (alt_noun(alt), alt_how(alt));
    let moved = if what == "reference" {
        format!("the reference in {0}", name)
    } else {
        format!("{0}'s {1}", name, what)
    };
    if let Some(skipped) = skipped_break_alt(alt) {
        let first = format!("{skipped}.");
        if alt.in_loop {
            format!("{first} The borrow checker still checks the move of {moved}")
        } else {
            format!("{first} The borrow checker still checks the move of {moved}, so {name} can't be used after the {noun}")
        }
    } else if alt.runtime == AltRuntime::Selected {
        let restriction = if alt.in_loop { String::new() } else { format!(", so {name} can't be used after the {noun}") };
        format!("{moved} is moved to {to} when the {noun} ends with {how}{restriction}")
    } else if alt.in_loop {
        format!("{0} is moved to {1} if the {noun} ended with {2}", moved, to, how)
    } else {
        format!(
            "{0} may have been moved: the {noun} can end with {1}, which moves {2} to {3}, so {0} can't be used after the {noun}",
            name, how, moved, to
        )
    }
}

// The same when the loop is what the function returns (#1171): the value
// goes to the caller, and nothing comes after the loop.
pub fn event_dot_break_alt_move_to_caller(my_name: &String, alt: &crate::svg_generator::data::BreakAlt, what: &str) -> String {
    let name = styled_name_html(my_name);
    let moved = if what == "reference" {
        format!("the reference in {0}", name)
    } else {
        format!("{0}'s {1}", name, what)
    };
    if let Some(skipped) = skipped_break_alt(alt) { return skipped; }
    let when = if alt.runtime == AltRuntime::Selected { "when" } else { "if" };
    let verb = if alt.runtime == AltRuntime::Selected { "ends" } else { "ended" };
    format!("{moved} is moved to the caller {when} the {} {verb} with {}", alt_noun(alt), alt_how(alt))
}

pub fn closure_receiver(from: &str, callee: &str, mutable: bool, staged: bool) -> String {
    let who = styled_name_html(callee);
    let from = styled_name_html(from);
    let how = if mutable { "mutable reference" } else { "shared reference" };
    let access = if mutable { "may read or write through it" } else { "may read through it" };
    let mut title = if staged {
        format!("{from} is borrowed by {how} as the receiver before the arguments are evaluated. If they finish, {who} {access}")
    } else {
        format!("Calling {who} borrows {from} by {how} as the receiver. The call {access}")
    };
    if mutable {
        title.push_str(&format!(". Other code can't use {from} while this mutable borrow is live"));
    }
    title
}

pub fn unique_closure_capture(from: &ResourceTy, to: &ResourceTy) -> String {
    let reference = styled_name_html(&from.name());
    let closure = styled_name_html(&to.name());
    format!("{closure} captures {reference} by unique immutable borrow. The closure can write through {reference}, and other code cannot use {reference} while the capture is live")
}

// `f()` of a closure rustc inferred to be `FnOnce` (#271): `f` is
// moved into the call, and each value it captured by value is dropped
// or moved out of it inside the call. `fates` comes from the closure
// body's MIR.
pub fn event_dot_closure_call_once(
    my_name: &String,
    fates: Option<&[crate::svg_generator::data::CapturedFate]>,
    timing: crate::svg_generator::data::CallTiming,
) -> String {
    use crate::facts::call_relationships::CaptureFate::*;
    let f = styled_name_html(my_name);
    use crate::svg_generator::data::CallTiming;
    let prefix = match timing {
        CallTiming::Skipped => return format!("The call to {f} is skipped at runtime"),
        CallTiming::Never => return format!("{f} is moved before the arguments are evaluated. The call never starts."),
        CallTiming::AfterArguments => format!("{f} is moved before the arguments are evaluated. If they finish, "),
        CallTiming::Direct => String::new(),
    };
    let mut msg = format!(
        "{prefix}{f} is moved into the call (FnOnce::call_once takes its receiver by value). After the move, {f} cannot be called again unless it is reinitialized");
    for fate in fates.into_iter().flatten() {
        let s = styled_name_html(&fate.name);
        let outcomes = &fate.outcomes;
        let known: Vec<_> = outcomes.iter().filter_map(|outcome| match outcome {
            Dropped if fate.needs_drop => Some("dropped during the call"),
            Dropped => Some("consumed during the call (it has nothing to drop)"),
            Returned => Some("moved out as the call's result"),
            Transferred => Some("transferred out of the closure during the call"),
            ScopeEnd => Some("kept until it goes out of scope (it has nothing to drop)"),
            NoExit | Unknown => None,
        }).collect();
        if known.is_empty() { continue; }
        let after_arguments = timing == CallTiming::AfterArguments;
        let (condition, verb, tail) = match known.as_slice() {
            [_] if outcomes.contains(&Returned) && outcomes.contains(&NoExit) && !outcomes.contains(&Unknown) =>
                ("If the call returns, ", "is", "moved out of the closure as the call's result".to_owned()),
            [_] if outcomes.len() == 1 => (
                if after_arguments { "If the call starts, " } else { "" },
                "is",
                if outcomes.contains(&Returned) { "moved out of the closure as the call's result".to_owned() } else { known[0].to_owned() },
            ),
            _ => (if after_arguments { "If the call starts, " } else { "" }, "may be", known.join(" or ")),
        };
        let subject = if fate.borrowed {
            let the = if condition.is_empty() { "The" } else { "the" };
            format!("{the} value held in {f}'s capture of {s}")
        } else {
            format!("{s}, which {f} captured,")
        };
        msg.push_str(&format!(". {condition}{subject} {verb} {tail}"));
    }
    msg
}

/// At a conditional drop, rustc tests whether the binding currently holds
/// a closure. Calls and moves can explain why the slot is empty.
pub fn event_dot_closure_go_out_of_scope_maybe_moved(my_name: &String, count: usize, called: bool, moved: bool) -> String {
    let name = styled_name_html(my_name);
    let capture = if count == 1 { "resource is" } else { "resources are" };
    let reason = match (called, moved) {
        (true, true) => " A consuming call or a move takes the closure out of the binding.",
        (true, false) => " A consuming call takes the closure out of the binding.",
        (false, true) => " A move takes the closure out of the binding.",
        _ => "",
    };
    format!("{name} goes out of scope. Its captured {capture} dropped here if {name} still holds the closure (Rust tracks this with a runtime drop flag).{reason}")
}


/* Arrow titles, and the other tooltip prose the renderers used to build
 * inline. The renderers (`data.rs`, `timeline_panel.rs`) choose
 * geometry; the words live here, so every message can be checked
 * against Rust's semantics in one file. */

use crate::svg_generator::data::{DeepPlace, ExternalEvent, FieldLenders, Function, LoopHead, ImplicitRef, ResourceTy, StoredIn, rc_call_of, returned_closure};

// set style for code string
static SPAN_BEGIN : &'static str = "&lt;span style=&quot;font-family: 'Source Code Pro', Consolas, 'Ubuntu Mono', Menlo, 'DejaVu Sans Mono', monospace, monospace !important;&quot;&gt;";
static SPAN_END : &'static str = "&lt;/span&gt;";

/// A name in code font for a tooltip, escaped (see
/// `escape_tooltip_name`).
pub fn styled_name_html(name: &str) -> String {
    // (fx5: single mode keeps the words of a place phrase out of code font.)
    if crate::svg_generator::svg_frontend::timeline_panel::single::enabled() {
        if let Some(html) = phrase_html(name) { return html; }
    }
    code_html(name)
}

fn code_html(name: &str) -> String {
    SPAN_BEGIN.to_string() + &escape_tooltip_name(name) + SPAN_END
}

/// fx5: a place written as a phrase ("a shared reference to x", "the Some
/// payload of o", "field a of p.q", "the value returned by f") with only its
/// code (the names, variants and fields) in code font and the words around
/// them plain. `None` for a name that is code as a whole (`x`, `p.q`, `*r`).
fn phrase_html(name: &str) -> Option<String> {
    // The phrases that are words from end to end.
    const WORDS: [&str; 14] = ["a shared reference", "a mutable reference", "the inline closure call", "an implicit dereference", "the match", "a comparison", "the caller", "a temporary value", "a tuple", "an array", "a reference",
        "the return value for the caller", "the indexing", "the implicit dereference"];
    if WORDS.contains(&name) { return Some(name.to_owned()); }
    // " on the successful `?` path" after a place.
    if let Some(head) = name.strip_suffix(" on the successful `?` path") {
        let head = phrase_or_code(head);
        return Some(format!("{head} on the successful `?` path"));
    }
    // Words, then a place: "a shared reference to REST".
    const LEADS: [&str; 20] = ["a shared reference to ", "a mutable reference to ", "the value previously taken from ",
        "the value returned by ", "the value created by ", "the temporary created by ", "an initialized part of ",
        "each element of ", "a capture of ", "an element of ", "the value pointed to by ", "the call ",
        "the argument passed to ", "the closure passed to ", "the value moved out of ", "the index ",
        "a reference in ", "the static ", "the indexing ", "the dereference "];
    for lead in LEADS {
        if let Some(rest) = name.strip_prefix(lead) {
            if rest.is_empty() { return None; }
            // (A `for` loop's iterator: "the for loop over v".)
            return Some(format!("{lead}{}", phrase_or_code(rest)));
        }
    }
    if name == "the if let" { return Some(format!("the {}", code_html("if let"))); }
    // "the second of the 2 temporaries created by REST" (D25).
    if let Some((head, rest)) = name.strip_prefix("the ").and_then(|r| r.split_once(" temporaries created by ")) {
        if head.split_once(" of the ").is_some_and(|(ordinal, n)| !ordinal.contains(' ') && n.chars().all(|c| c.is_ascii_digit())) {
            return Some(format!("the {head} temporaries created by {}", phrase_or_code(rest)));
        }
    }
    // "the expression `a + b`", like "the result of".
    if let Some(expr) = name.strip_prefix("the expression `").and_then(|r| r.strip_suffix('`')) {
        return Some(format!("the expression `{}`", code_html(expr)));
    }
    // "nums to &[i32]": a coercion's source and target type.
    if let Some((from, ty)) = name.split_once(" to &").filter(|(from, _)| !from.contains(' ') || from.starts_with("(*")) {
        return Some(format!("{} to {}", phrase_or_code(from), code_html(&format!("&{ty}"))));
    }
    // "the result of `a + b`": the backticks stay (the plain text), the expression is code.
    if let Some(expr) = name.strip_prefix("the result of `").and_then(|r| r.strip_suffix('`')) {
        return Some(format!("the result of `{}`", code_html(expr)));
    }
    // "the value obtained by converting REST to Box<dyn Display>".
    if let Some((from, ty)) = name.strip_prefix("the value obtained by converting ").and_then(|r| r.rsplit_once(" to ")) {
        return Some(format!("the value obtained by converting {} to {}", phrase_or_code(from), code_html(ty)));
    }
    // "the flagged field of the Occupied variant in *self".
    if let Some((field, rest)) = name.strip_prefix("the ").and_then(|r| r.split_once(" field of ")) {
        if !field.contains(' ') && rest.starts_with("the ") {
            return Some(format!("the {} field of {}", code_html(field), phrase_or_code(rest)));
        }
    }
    if let Some(rest) = name.strip_prefix("the for loop over ") {
        return Some(format!("the {} loop over {}", code_html("for"), phrase_or_code(rest)));
    }
    // A branch path's label, "If / Else", "If let": each part is code.
    if name.split(" / ").next().is_some_and(|first| matches!(first, "If" | "Else" | "If let")) && name.contains(" / ") {
        return Some(name.split(" / ").map(code_html).collect::<Vec<_>>().join(" / "));
    }
    // "the Some payload of REST", "the Cons variant of REST".
    if let Some(after) = name.strip_prefix("the ") {
        for (marker, nouns) in [(" payload of ", "payload"), (" variant of ", "variant"), (" variant in ", "variant")] {
            if let Some((variant, rest)) = after.split_once(marker) {
                if !variant.is_empty() && !variant.contains(' ') && variant.starts_with(char::is_uppercase) {
                    return Some(format!("the {} {nouns} {} {}", code_html(variant), marker.trim().rsplit(' ').next().unwrap_or("of"), phrase_or_code(rest)));
                }
            }
        }
    }
    // "field F of REST", "element N of REST".
    for (noun, marker) in [("field ", " of "), ("element ", " of ")] {
        if let Some((part, rest)) = name.strip_prefix(noun).and_then(|a| a.split_once(marker)) {
            if !part.is_empty() && !part.contains(' ') && !rest.is_empty() {
                let part = if part.chars().all(|c| c.is_ascii_digit()) { part.to_owned() } else { code_html(part) };
                return Some(format!("{noun}{part} of {}", phrase_or_code(rest)));
            }
        }
    }
    if let Some(callee) = name.strip_prefix("a tuple passed to ") {
        return Some(format!("a tuple passed to {}", code_html(callee)));
    }
    // "a Some value", "a Pair value passed to REST".
    if let Some(after) = name.strip_prefix("a ").or_else(|| name.strip_prefix("an ")) {
        let article = &name[..name.len() - after.len()];
        let (variant, rest) = after.split_once(" value")?;
        if !variant.is_empty() && !variant.contains(' ') && variant.starts_with(char::is_uppercase) {
            return Some(match rest.strip_prefix(" passed to ") {
                Some(callee) => format!("{article}{} value passed to {}", code_html(variant), code_html(callee)),
                None if rest.is_empty() => format!("{article}{} value", code_html(variant)),
                None => return None,
            });
        }
    }
    // "(*REST)": a dereference of a phrase.
    if let Some(inner) = name.strip_prefix("(*").and_then(|r| r.strip_suffix(')')) {
        let inner = phrase_html(inner)?;
        return Some(format!("{}{inner}{}", code_html("(*"), code_html(")")));
    }
    embedded_phrase(name)
}

/// A phrase inside an expression: `slots[the value previously taken from i]`,
/// `(*the Some payload of op).0`.
fn embedded_phrase(name: &str) -> Option<String> {
    const TAKEN: &str = "the value previously taken from ";
    if let Some(at) = name.find(TAKEN) {
        let after = &name[at + TAKEN.len()..];
        let end = after.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).unwrap_or(after.len());
        if end == 0 { return None; }
        let before = if at == 0 { String::new() } else { code_html(&name[..at]) };
        let rest = &after[end..];
        let rest = if rest.is_empty() { String::new() } else { phrase_or_code(rest) };
        return Some(format!("{before}{TAKEN}{}{rest}", code_html(&after[..end])));
    }
    if let Some(at) = name.find("(*the ") {
        let inner = &name[at + 2..];
        let close = inner.find(')')?;
        let phrase = phrase_html(&inner[..close])?;
        let before = code_html(&name[..at + 2]);
        let rest = &inner[close..];
        return Some(format!("{before}{phrase}{}", code_html(rest)));
    }
    None
}

fn phrase_or_code(name: &str) -> String {
    phrase_html(name).unwrap_or_else(|| code_html(name))
}

/// Whether `r` is a function (a call's result comes from it).
fn is_fn_rap(r: &ResourceTy) -> bool {
    r.extract_rap().is_some_and(|rap| rap.is_fn())
}

pub fn arrow_title(e: &ExternalEvent) -> String {
    match e {
        ExternalEvent::Bind{ .. } => {
            String::from("Bind")
        },
        ExternalEvent::Copy{ is_partial, from, to, closure_value, .. } => {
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
        ExternalEvent::Move{ is_partial, from, to, closure_value, .. } => {
            if *is_partial { String::from("Partial move") }
            else if to.is_closure() && is_fn_rap(from) { String::from("Closure returned") }
            else if to.is_closure() && !*closure_value { String::from("Closure capture (move)") }
            else { String::from("Move") }
        },
        ExternalEvent::StaticBorrow{ is_partial, is_reborrow, to, via, .. } => {
            if *is_partial { String::from("Partial immutable borrow") }
            // A closure capturing `*r` through a reference r (#277).
            // A closure a call returned keeps the borrow (#686); its
            // suffix says why (`arrow_borrow_via_call_suffix`).
            else if to.is_closure() && *is_reborrow && !returned_closure(via) { String::from("Closure capture (immutable reborrow)") }
            else if to.is_closure() && !returned_closure(via) { String::from("Closure capture (immutable borrow)") }
            else if *is_reborrow { String::from("Immutable reborrow") }
            else { String::from("Immutable borrow") }
        },
        ExternalEvent::MutableBorrow{ is_partial, is_reborrow, to, via, .. } => {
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
        ExternalEvent::PassByMutableReference{ .. } => {
            String::from("Pass by mutable reference")
        },
        ExternalEvent::PassByStaticReference{ .. } => {
            String::from("Pass by immutable reference")
        },
        _ => panic!("internal state: external event has no pass-by-reference title"),
    }
}

/// The title of the arrow from a function to the caller (`f` returns a
/// value): `copy` for a Copy-typed value, `named_call` when the callee is
/// a real function rather than a constructor or macro. An overloaded
/// operator's result (D19) is named by its expression, `a + b`, never by
/// the operator's symbol or method.
pub fn arrow_fn_return_title(copy: bool, named_call: bool, styled_fn: &str, f: &Function) -> String {
    if f.written.as_deref().is_some_and(|w| crate::facts::draw_model::operator_written(w).is_some()) || w_is_method_call(f) {
        let result = function_result(f, "value");
        return if copy { format!("Copy of {result} to the caller") } else { format!("Move from {result} to the caller") };
    }
    match (copy, named_call) {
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
    match (method, expression) {
        ("eq" | "ne" | "lt" | "le" | "gt" | "ge" | "partial_cmp", Some(e)) => format!("the comparison {e}"),
        ("eq" | "ne" | "lt" | "le" | "gt" | "ge" | "partial_cmp", None) => "a comparison".to_owned(),
        // (D52: the construct as D52 names it, as the end sentences do.)
        ("index" | "index_mut", Some(e)) => format!("the indexing {e}"),
        ("index" | "index_mut", None) => "an index expression".to_owned(),
        ("deref" | "deref_mut", Some(e)) => e.to_owned(),
        ("deref" | "deref_mut", None) => "an implicit dereference".to_owned(),
        (m, Some(e)) if m.ends_with("_assign") => format!("the compound assignment {e}"),
        (_, Some(e)) => format!("the expression {e}"),
        (_, None) => "an operator expression".to_owned(),
    }
}

pub fn field_carried_with(field: &str, into: &str, parent: &str, dest: &str) -> String {
    format!("{} travels with {} when the whole value moves into {}, becoming {}",
        styled_name_html(field), styled_name_html(parent), styled_name_html(dest), styled_name_html(into))
}

pub fn loan_kind_word(loan: &crate::facts::LoanInfo) -> Option<&'static str> {
    use crate::facts::semantics::LoanKind;
    match LoanKind::from_fact(loan.kind) {
        LoanKind::Mutable => Some("mutable"), LoanKind::Shared => Some("shared"), LoanKind::Unique => Some("unique immutable"), _ => None,
    }
}

/// The named holder carried this loan and the whole lender is usable on
/// its normal successor. Retain the distinction between a return and a move.
pub fn arrow_repoint_release(from: &ResourceTy, to: &ResourceTy, kind: &str) -> String {
    let holder = styled_name_html(&from.name());
    let lender = styled_name_html(&to.name());
    let value = if crate::svg_generator::data::holds_copy_value(to) { "value" } else { "resource" };
    format!("{holder}'s {kind} borrow of {lender} ends. This borrow no longer restricts access to {lender}. Ending the borrow doesn't move the {value}")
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

/// An end arrow is anchored on the lender's column. Only an identified
/// loan supplies its kind and borrowed place. A holder can carry different
/// loans on different incoming paths.
pub fn arrow_end_title(from: &ResourceTy, to: &ResourceTy, static_lender: Option<&StaticLender>,
    of_ref_var: bool, loan: Option<&crate::facts::LoanInfo>, kind: Option<&str>,
    payload: Option<&(String, &'static str)>, named_end: Option<bool>) -> String {
    let holder = styled_name_html(&from.name());
    if from.is_same_underlying(to) {
        if let Some(lender) = static_lender {
            return arrow_borrow_of_static_ends(&from.name(), kind == Some("mutable"), lender);
        }
        return format!("{holder}'s borrow ends (what it borrows from isn't shown)");
    }
    if let Some((parent, kind)) = payload {
        let parent = styled_name_html(parent);
        return format!("{holder}'s {kind} borrow of the value inside {parent} ends. This borrow no longer restricts access to {parent}");
    }
    let column = styled_name_html(&to.name());
    let box_payload = loan.is_some_and(|l| l.box_payload && l.whole.contains(&to.name()) && l.lender != to.name());
    let place = match loan {
        Some(l) if of_ref_var && l.lender == to.name() => format!("the reference slot {column}"),
        Some(l) if to.is_ref() && l.through.as_deref() == Some(&to.name()) && l.lender == format!("*{}", to.name()) =>
            format!("the data behind {column}"),
        Some(_) if box_payload => format!("the contents of {column}"),
        Some(l) if l.lender == to.name() =>
            styled_name_html(&l.lender),
        _ if of_ref_var => format!("the reference slot {column}"),
        _ if matches!(to, ResourceTy::Value(r) if r.is_ref()) => format!("the data behind {column}"),
        _ => column.clone(),
    };
    if let (Some(kind), Some(l)) = (kind, loan) {
        let temporary = l.temp_borrow.filter(|(binding, _)| l.issuance_path.is_empty()
            && from.extract_rap().and_then(|r| r.ref_local()) == Some(*binding)
            && l.lender_local.is_some() && to.extract_rap().and_then(|r| r.owner_local()) == l.lender_local);
        let named = (l.direct_holder.as_deref() == Some(&from.name())
            || l.kind == "unique" && l.direct_holders.contains(&from.name()))
            && (l.lender == to.name() || l.through.as_deref() == Some(&to.name()) && l.lender == format!("*{}", to.name()));
        if l.runs && l.issued_on.is_none() && (temporary.is_some() || named) {
            let plain = temporary.map_or_else(|| of_ref_var || crate::svg_generator::data::holds_copy_value(to), |(_, glue)| !glue);
            let value = if plain { "value" } else { "resource" };
            let access = if box_payload { &column } else { &place };
            return format!("{holder}'s {kind} borrow of {place} ends. This borrow no longer restricts access to {access}. Ending the borrow doesn't move the {value}");
        }
        let same_owner = to.extract_rap().and_then(|r| r.scope_local())
            .is_some_and(|local| l.lender_local == Some(local));
        if l.runs && same_owner && l.whole.contains(&to.name()) && named_end == Some(true)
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
    let mut title = format!("If {holder} holds a {borrow} affecting {place}, that borrow ends here. It no longer restricts access to {place}");
    if named_end == Some(false) && loan.is_some_and(|l| l.runs && l.whole.contains(&to.name()))
    {
        let value = held(of_ref_var || crate::svg_generator::data::holds_copy_value(to));
        title.push_str(&format!(". Ending the borrow doesn't move the {value}"));
    }
    title
}

pub fn event_dot_copy_field_in_moved_parent(field: &str, parent: &str) -> String {
    format!("{} moves as a whole, so {} is no longer accessible here. The field is still Copy",
        styled_name_html(parent), styled_name_html(field))
}

pub fn event_dot_copy_field_into_tuple(field: &str, parent: &str, tuple: &str) -> String {
    format!("{} moves as a whole into {}, carrying {} with it. The field is still Copy",
        styled_name_html(parent), format!("the temporary tuple {}", styled_name_html(tuple)), styled_name_html(field))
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

pub(crate) fn array_loan_release(holder: Option<&str>, lender: &str, kind: &str) -> String {
    let place = styled_name_html(lender);
    let subject = match (kind, holder) {
        ("mut", _) => format!("The original mutable borrow of {place}"),
        (_, Some(holder)) => format!("{}'s shared borrow of {place}", styled_name_html(holder)),
        _ => format!("The shared borrow of {place}"),
    };
    format!("{subject} ends. This borrow no longer restricts access to {place}.")
}

pub(crate) fn reference_hold_end(holder: &str, lender: &str, kind: &str) -> String {
    let holder = styled_name_html(holder);
    let lender = styled_name_html(lender);
    let borrow = if kind == "mut" { "original mutable borrow" } else { "shared borrow" };
    format!("{holder} stops using its shared reference. The {borrow} of {lender} remains live.")
}

pub(crate) const POSSIBLY_CONTINUING_LOANS: &str =
    "The borrow checker can keep borrows live after this use.";

pub(crate) fn continuing_loans(
    facts: &crate::facts::BodyFacts, loans: &crate::facts::repoints::ContinuingLoans,
    original_mutable: bool,
) -> String {
    use crate::facts::PlaceStep;
    use std::collections::{BTreeMap, BTreeSet};

    let lender = |id| {
        let mut seen = BTreeSet::new();
        let mut id = id;
        while seen.insert(id) {
            let loan = facts.loans.iter().find(|l| l.loan == id && l.runs)?;
            match loan.source {
                "borrow" => return Some(loan),
                "untracked" => id = *facts.definite_reborrow_sources.get(&id)?,
                _ => return None,
            }
        }
        None
    };
    let mut uncertain = false;
    let mut groups = BTreeMap::<_, BTreeMap<_, BTreeMap<usize, _>>>::new();
    for id in &loans.possible {
        let Some(loan) = loans.definite.contains(id).then(|| lender(*id)).flatten() else {
            uncertain = true;
            continue;
        };
        let Some(kind) = (if original_mutable && loan.kind == "mut" {
            Some("original mutable")
        } else {
            loan_kind_word(loan)
        }) else {
            uncertain = true;
            continue;
        };
        let projection = loan.payload.as_ref().or(loan.projected.as_ref());
        let label = projection.map_or_else(|| styled_name_html(&loan.lender), projected_place_html);
        // Copies and whole-pointee reborrows can lead back to the same
        // loan. Distinct loans still count when they share a display label.
        groups.entry(kind).or_default().entry(label).or_default().insert(loan.loan, projection);
    }
    let mut clauses = Vec::new();
    for (kind, places) in groups {
        let count: usize = places.values().map(BTreeMap::len).sum();
        let names: Vec<_> = places.into_iter().map(|(label, loans)| {
            if loans.len() > 1 {
                if let Some(Some(place)) = loans.values().next() {
                    if let Some((PlaceStep::Element, parent)) = place.steps.split_last() {
                        return format!("elements of {}", projected_steps_html(&place.base, parent));
                    }
                }
            }
            label
        }).collect();
        if count == 1 {
            clauses.push(format!("The {kind} borrow of {} remains live.", names[0]));
        } else {
            clauses.push(format!("The {kind} borrows of {} remain live.", join_names(&names)));
        }
    }
    if uncertain || clauses.is_empty() {
        clauses.push(POSSIBLY_CONTINUING_LOANS.to_owned());
    }
    clauses.join(" ")
}

/// The full title of an arrow between two columns: `arrow_title`, then
/// where it comes from and goes to, then the special cases (a returned
/// call result, an `Rc` call, a borrow ending, a `break` alternative, a
/// borrow a call result keeps).
pub fn arrow_full_title(external_event: &ExternalEvent, from: &ResourceTy, to: &ResourceTy, option_ref: bool, borrow_intro: Option<&String>) -> String {
    if let ExternalEvent::Move { carried_with: Some((parent, dest)), .. } = external_event {
        if !matches!(to, ResourceTy::Caller | ResourceTy::Anonymous) {
            return field_carried_with(&from.name(), &to.name(), parent, dest);
        }
    }
    let mut title = arrow_title(external_event);
    // complete title
    let styled_from_string = styled_name_html(&from.name());
    title = format!("{} from {}", title, styled_from_string);
    let styled_to_string = styled_name_html(&to.name());
    // A by-value capture of a closure literal passed to a call
    // goes into the closure, which is then passed to the callee.
    let into_closure = matches!(external_event,
        ExternalEvent::Move { into_closure: true, .. } | ExternalEvent::Copy { into_closure: true, .. });
    title = if into_closure {
        format!("{} into the closure passed to {}", title, styled_to_string)
    } else {
        format!("{} to {}", title, styled_to_string)
    };
    // `for w in words`: the arrow into the loop variable moves one
    // element out of the collection, not the collection (#850).
    if let ExternalEvent::Move { loop_head: LoopHead::Collection, .. } = external_event {
        title = format!("Move of each element of {} to {}", styled_from_string, styled_to_string);
    }
    // `for y in ys` with Copy elements: each is copied (#1372).
    if let ExternalEvent::Move { loop_head: LoopHead::CollectionCopy, .. } = external_event {
        title = format!("Copy of each element of {} to {}", styled_from_string, styled_to_string);
    }
    // `for (s, k) in names`: one arrow per binding, for the part of each
    // element it gets (#1390).
    if let ExternalEvent::Move { loop_head: LoopHead::Part { path, copy, .. }, .. } = external_event {
        let what = if *copy { "Copy" } else { "Move" };
        title = format!("{} of {} to {}", what, element_part("each element", path, &styled_from_string), styled_to_string);
    }
    if let (ExternalEvent::Move { .. }, ResourceTy::Value(ResourceAccessPoint::Function(f))) = (external_event, from) {
        if f.mir_result && f.callable_result && !to.is_closure() {
            title = arrow_callable_result(f, &styled_to_string);
        } else if !into_closure && title.starts_with("Move from ") && f.written.as_deref().is_some_and(|w| crate::facts::draw_model::operator_written(w).is_some()
            // (D17/D22: a method the source calls on a receiver, `s1.clone`,
            // is named whole, never by the bare method.)
            || w_is_method_call(f)) {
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
    // `if let Some(&x) = v.get(0)`: what x gets is the value the
    // returned reference points to (#874), from a call or a constructor.
    if let (ExternalEvent::Copy { into_closure: false, pointee: Some(part), .. }, ResourceTy::Value(ResourceAccessPoint::Function(f))) = (external_event, from) {
        let what = if *part { "a value inside the value" } else { "the value" };
        title = format!("Copy of {} pointed to by {} to {}", what,
            match (&f.written, f.inside.as_deref()) {
                (Some(_), Some(w)) if f.mir_result && !w.is_empty() => call_returns(f, &format!("the reference inside the {w}")),
                (Some(_), _) if f.mir_result => call_returns(f, "a reference inside the value"),
                _ => reference_inside_call(&styled_from_string, &f.name, f.inside.as_deref(), f.mir_result, f.mir_constructor),
            }, styled_to_string);
    }
    if let (ExternalEvent::Copy { into_closure: false, .. }, ResourceTy::Value(ResourceAccessPoint::Function(f))) = (external_event, from) {
        let is_call = f.call_kind.map_or(f.mir_result || !f.mir_constructor && !f.name.ends_with('!'),
            |kind| kind == crate::facts::semantics::CallKind::Function);
        if is_call && title.starts_with("Copy from ") {
            // When `to` gets only part of the result (a pattern or
            // `?`), mirror the dot's wording (#733): never claim the
            // call returns the copied value itself.
            let inside = f.inside.as_deref();
            // `let x = Some(one());`: the value goes into a Some value
            // that x holds (#1183).
            let wrapped = match external_event {
                ExternalEvent::Copy { into_ctor: Some(c), .. } => Some(ctor_value_phrase(c)),
                _ => None,
            };
            let value = function_result_value(f);
            title = match (inside, wrapped) {
                (None, Some(w)) if f.mir_result => format!("{styled_to_string} receives {w} holding {value}"),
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
    if matches!(external_event, ExternalEvent::Move { .. }) {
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
    if let Some(intro) = borrow_intro { title.clone_from(intro); }
    if let ExternalEvent::Move { break_alt: Some(alt), .. }
         | ExternalEvent::Copy { break_alt: Some(alt), .. }
         | ExternalEvent::StaticBorrow { break_alt: Some(alt), .. }
         | ExternalEvent::MutableBorrow { break_alt: Some(alt), .. } = external_event {
        if let Some(skipped) = skipped_break_alt(alt) {
            return skipped;
        }
        title.push_str(&break_alt_if_suffix(alt));
    }
    if let ExternalEvent::StaticBorrow { via: Some(via), .. }
         | ExternalEvent::MutableBorrow { via: Some(via), .. } = external_event {
        title.push_str(&arrow_borrow_via_call_suffix(&to.name(), &via.func, &via.lenders, via.also_unnamed, &via.tie, via.carrier, &via.passed_on, option_ref));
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

/// The one arrow drawn for a reference field's borrows from, or borrow
/// ends to, several lenders on one row (#1354, `FieldLenders`): the
/// field holds one reference, which may point into any of `lenders`,
/// and the borrow checker keeps all of them borrowed while it is in use.
/// The end names the possible lenders and releases this borrow on each.
pub fn arrow_field_lenders_title(external_event: &ExternalEvent, from: &ResourceTy, to: &ResourceTy, group: &FieldLenders, previous: bool, option_ref: bool) -> String {
    let lenders = &group.lenders;
    let all = if lenders.len() == 2 { "both" } else { "all of them" };
    if group.end {
        if group.constraint_end {
            return field_constraint_end(&from.name(), lenders);
        }
        let field = styled_name_html(&from.name());
        let places = or_list(lenders);
        let which = if previous { "The earlier reference" } else { "The reference" };
        format!("{which} in {field} no longer keeps {places} borrowed. The borrow checker can still restrict {all} through other references")
    } else {
        let title = arrow_full_title(external_event, from, to, option_ref, None);
        let field = styled_name_html(&to.name());
        let title = title.replacen(&format!(" from {}", styled_name_html(&from.name())), &format!(" from {}", or_list(lenders)), 1);
        // A call's result says why already (`arrow_borrow_via_call_suffix`).
        if matches!(external_event, ExternalEvent::StaticBorrow { via: Some(_), .. } | ExternalEvent::MutableBorrow { via: Some(_), .. }) {
            title
        } else {
            format!("{title}: the borrow checker keeps {all} borrowed while {field} is in use")
        }
    }
}

pub fn is_forwarded_borrow(tie: &ArgTie, lenders: usize) -> bool {
    lenders >= 2 && tie.tied.len() == 1 && tie.stored_in.is_empty() && !tie.via_outlives && !tie.holds_all
}

pub fn event_dot_forwarded_borrow(name: &String, via: &crate::svg_generator::data::BorrowVia, lenders: &[String]) -> String {
    let suffix = arrow_borrow_via_call_suffix(name, &via.func, lenders, via.also_unnamed, &via.tie, via.carrier, &via.passed_on, false);
    format!("The borrow checker tracks {} as possible lenders for {}{suffix}", or_list(lenders), styled_name_html(name))
}

pub(crate) fn field_constraint_end(name: &str, lenders: &[String]) -> String {
    let field = styled_name_html(name);
    let places = lenders.iter().map(|lender| styled_name_html(lender)).collect::<Vec<_>>();
    format!("The borrow checker stops tracking the borrows of {} through {field}. Other references can still keep those places borrowed.", join_names(&places))
}

pub(crate) fn call_slot_loan_end(slot: &str, lender: &str, mutable: bool, of_ref_var: bool) -> String {
    let slot = styled_name_html(slot);
    let lender = styled_name_html(lender);
    let lender = if of_ref_var { format!("the reference slot {lender}") } else { lender };
    let kind = if mutable { "mutable" } else { "shared" };
    format!("{slot}'s {kind} borrow of {lender} ends. This borrow no longer restricts access to {lender}.")
}

/// The field's own dot where those borrows start (`arrow_field_lenders_title`).
pub fn event_dot_field_lenders_borrow(my_name: &String, lenders: &[String], mutable: bool) -> String {
    let (all, names) = (if lenders.len() == 2 { "both" } else { "all of them" }, or_list(lenders));
    format!("The borrow checker treats {names} as possible lenders to {}. It keeps {all} {}borrowed while the field is in use",
        styled_name_html(my_name), if mutable { "mutably " } else { "" })

}

/// The field's own dot where they end.
pub fn event_dot_field_lenders_end(my_name: &String, lenders: &[String]) -> String {
    format!(
        "The reference in {} no longer keeps its possible lenders borrowed ({})",
        styled_name_html(my_name), or_list(lenders)
    )
}

/// The title of the call icon on the dot of an argument passed by
/// reference (`f(&s)`, `f(&mut s)`): `from_variable` is lent to
/// `function`.
pub fn arrow_call_title(external_event: &ExternalEvent, function: &Function, from_variable: &ResourceTy,
    by_value: Option<(bool, bool, bool)>, projected: Option<&str>) -> String {
    let styled_from_name = styled_name_html(&from_variable.name());
    if function.call_receiver == Some(true) {
        let call = mutable_receiver_call(function);
        return format!("{styled_from_name} is passed to {call} by mutable reference. The call may read or write it");
    }
    let styled_fn_name = match &function.operator_phrase {
        Some(phrase) => phrase.split('`').enumerate().map(|(i, part)| if i % 2 == 1 { styled_name_html(part) } else { part.to_owned() }).collect(),
        None => styled_name_html(&function.name),
    };
    // (A sentence that starts with the operator's words: "The comparison ...".)
    let fn_subject = match styled_fn_name.strip_prefix("the ") {
        Some(rest) => format!("The {rest}"),
        None => styled_fn_name.clone(),
    };
    // `k[0].push('!')` with k an array of `&mut String` (#1319): push
    // writes through the reference in k[0], not through k's value.
    let styled_via = match external_event {
        ExternalEvent::PassByMutableReference { deep: Some(d @ DeepPlace { elem: Some(_), .. }), .. }
        | ExternalEvent::PassByStaticReference { deep: Some(d @ DeepPlace { elem: Some(_), .. }), .. } =>
            styled_name_html(&d.via(&from_variable.name())),
        _ => styled_from_name.clone(),
    };

        let (implicit, of_ref_var, mutable, reborrow) = match external_event {
            ExternalEvent::PassByStaticReference { implicit, of_ref_var, .. } => (implicit, *of_ref_var, false, false),
            ExternalEvent::PassByMutableReference { implicit, of_ref_var, is_reborrow, .. } => (implicit, *of_ref_var, true, *is_reborrow),
            _ => unreachable!("expected a pass-by-reference event"),
        };
        // Reborrow note for the call-dot tooltip. `f(r)`
        // with r: `&mut T` and f taking `&mut T` is
        // compiler-rewritten to `f(&mut *r)`: r isn't
        // moved, it's unusable while the reborrow is live
        // and usable again afterwards. When f's result
        // can't carry a borrow, the reborrow ends when f
        // returns; otherwise (`let w = first(r);`) it can
        // last as long as the result, so don't promise
        // "until f returns". No note for `&T` arguments:
        // passing a shared reference copies it, and r is
        // read-only before, during and after the call.
        let reborrow_suffix: String = match external_event {
            ExternalEvent::PassByMutableReference { is_reborrow: true, terminal: Some(_), .. } => format!(
                " (mutable reborrow — {} cannot be used while the reborrow is live)", styled_from_name,
            ),
            ExternalEvent::PassByMutableReference { is_reborrow: true, ends_at_call: true, .. } => format!(
                " (mutable reborrow — {} can't be used until {} returns)",
                styled_from_name, styled_fn_name,
            ),
            ExternalEvent::PassByMutableReference { is_reborrow: true, ends_at_call: false, .. } => format!(
                " (mutable reborrow — {} can't be used while the reborrow is live)",
                styled_from_name,
            ),
            _ => String::new(),
        };
        // `&self` method on a value with interior mutability
        // (`c.set(2)` on a Cell, `cell.borrow_mut()`,
        // `m.lock()`, atomics): the borrow checker sees a
        // shared borrow, but the value inside can change,
        // so "reads from" would be false (#203).
        let interior_mut = matches!(external_event, ExternalEvent::PassByStaticReference { implicit: ImplicitRef::No | ImplicitRef::Autoref | ImplicitRef::Receiver { .. }, .. })
            && from_variable.extract_rap().map_or(false, |r| r.has_interior_mut());
        // The same through a shared reference to such a value (`r.set(2)`
        // with `r: &Cell<i32>`, #1149).
        let interior_mut_through_ref = matches!(external_event, ExternalEvent::PassByStaticReference { pointee_interior_mut: true, .. });
        // The callee's signature lets it store the reference
        // (`point(&mut hold, &t)`, #513): the borrow lasts past
        // the call, until the borrow checker ends it.
        let stored_suffix: String = match external_event {
            ExternalEvent::PassByStaticReference { stored_in: StoredIn(Some(place), moved_to, copied_to, alternatives, cloned_to, moves_of_clone, made_to), .. }
            | ExternalEvent::PassByMutableReference { stored_in: StoredIn(Some(place), moved_to, copied_to, alternatives, cloned_to, moves_of_clone, made_to), .. } => {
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
        let alt = match external_event {
            ExternalEvent::PassByStaticReference { break_alt: Some(alt), .. }
            | ExternalEvent::PassByMutableReference { break_alt: Some(alt), .. } => Some(alt),
            _ => None,
        };
        let alt_suffix = alt.map_or(String::new(), break_alt_if_suffix);
        if let Some((mutable, through, reads)) = by_value {
            let kind = if mutable { "mutable" } else { "shared" };
            let place = projected.unwrap_or(&styled_via);
            let how = if projected.is_none() && through { "through" } else { "to" };
            let read = if reads { format!(". {fn_subject} may read it") } else { String::new() };
            format!("A {kind} reference {how} {place} is passed by value to {styled_fn_name}{read}{alt_suffix}{reborrow_suffix}{stored_suffix}")
        } else if interior_mut_through_ref {
            let msg = fn_dot_shared_ref_interior_mut(
                &function.name, &from_variable.name(),
                matches!(external_event, ExternalEvent::PassByStaticReference { refcell_borrow_mut: true, .. }));
            alt.map_or(msg.clone(), |a| with_break_alt_lend(&msg, a)) + &stored_suffix
        } else if interior_mut {
            let msg = fn_dot_shared_borrow_interior_mut(
                &function.name, &from_variable.name(),
                matches!(external_event, ExternalEvent::PassByStaticReference { refcell_borrow_mut: true, .. }));
            alt.map_or(msg.clone(), |a| with_break_alt_lend(&msg, a)) + &stored_suffix
        } else {
            let kind = if mutable { "mutable" } else { "shared" };
            let receiver = match implicit {
                ImplicitRef::Receiver { autoref: true, .. } => " (as self, implicitly borrowed)",
                ImplicitRef::Receiver { autoref: false, .. } => " (as self)",
                ImplicitRef::Autoref | ImplicitRef::Comparison { .. } => " (implicitly borrowed)",
                _ => "",
            };
            let access = if mutable { "read or write" } else { "read" };
            let call = if matches!(external_event, ExternalEvent::PassByMutableReference { manually_takes: true, .. }) {
                format!("{fn_subject} takes an exclusive borrow of the ManuallyDrop wrapper and reads out the inner value, leaving the wrapper's storage unchanged{alt_suffix}")
            } else if matches!(external_event, ExternalEvent::PassByMutableReference { terminal: Some(crate::facts::TerminalArgument::Formatted), .. }) {
                format!("A mutable reference through {styled_via} is passed to {styled_fn_name}{alt_suffix}. {fn_subject} passes a shared reference to its parameter to the panic formatter")
            } else if let ImplicitRef::Capture { place, unique, interior_mut } = implicit {
                let how = if *unique { "unique immutable reference" } else if mutable { "mutable reference" } else { "reference" };
                let access = if *interior_mut && !mutable && !unique { ". Its contents can change even through a shared borrow" } else { "" };
                format!("{fn_subject} captures {} by {how}{alt_suffix}{access}", styled_name_html(place))
            } else if let ImplicitRef::MacroArg { place } | ImplicitRef::FormatArg { place } = implicit {
                let purpose = if matches!(implicit, ImplicitRef::FormatArg { .. }) { " for formatting" } else { "" };
                let operand = place.as_deref().map(styled_name_html).unwrap_or_else(|| "its argument".into());
                let kept = if place.is_some() { format!("{operand} isn't moved") } else { "the borrow doesn't move the argument".into() };
                format!("{fn_subject} borrows {operand}{purpose} through an implicit {kind} reference{alt_suffix}, so {kept}")
            } else if let ImplicitRef::Comparison { place } | ImplicitRef::Receiver { place, .. } = implicit {
                if matches!(implicit, ImplicitRef::Receiver { .. }) && from_variable.is_ref()
                    && !of_ref_var && place.as_deref() == Some(&format!("*{}", from_variable.name())) {
                    format!("A {kind} reference through {styled_via} is passed to {styled_fn_name}{receiver}{alt_suffix}. {fn_subject} may {access} through it")
                } else if let Some(p) = place {
                    let operand = styled_name_html(p);
                    format!("{operand} is passed to {styled_fn_name} by {kind} reference{receiver}{alt_suffix}. {fn_subject} may {access} it")
                } else {
                    format!("{fn_subject} takes a {kind} reference{receiver}{alt_suffix}. It may {access} through that reference")
                }
            } else if reborrow && matches!(from_variable, ResourceTy::DerefField(..)) {
                format!("A {kind} reference to {styled_via} is passed to {styled_fn_name}{receiver}{alt_suffix}. {fn_subject} may {access} through it")
            } else if reborrow || (!of_ref_var && matches!(from_variable, ResourceTy::Value(r) if r.is_ref())) {
                format!("A {kind} reference through {styled_via} is passed to {styled_fn_name}{receiver}{alt_suffix}. {fn_subject} may {access} through it")
            } else {
                format!("{styled_via} is passed to {styled_fn_name} by {kind} reference{receiver}{alt_suffix}. {fn_subject} may {access} it")
            };
            format!("{call}{reborrow_suffix}{stored_suffix}")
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
        (ByValue { .. }, _) => "",
    }
}

/// A column's name when no message could be built for it (a fallback the
/// dot's own text normally replaces).
pub fn event_dot_unknown_owner() -> String {
    "Unknown Resource Owner Value".to_owned()
}

/// The `return` on each of `lines`, as one phrase: "the `return` on
/// line 3", "the `return` on line 3 or 7".
fn returns_on_lines(lines: &[usize]) -> String {
    match lines.split_last() {
        None => String::new(),
        Some((last, [])) => format!("the `return` on line {}", last),
        Some((last, init)) => {
            let init: Vec<String> = init.iter().map(|l| l.to_string()).collect();
            format!("the `return` on line {} or {}", init.join(", "), last)
        }
    }
}

/// What a drop at the end of a loop (or after it) adds when `return`s
/// directly in the loop body (#1020) may leave the function first and
/// drop it there instead: " (or at the `return` on line 3, if that runs
/// first)". Empty without any.
pub fn or_at_returns(lines: &[usize]) -> String {
    match lines {
        [] => String::new(),
        [_] => format!(" (or at {}, if that runs first)", returns_on_lines(lines)),
        _ => format!(" (or at {}, if one of them runs first)", returns_on_lines(lines)),
    }
}

/// The `return` that runs of those on `lines`: "the `return` on line
/// 3", "whichever `return` (line 3 or 7) runs".
fn whichever_return(lines: &[usize]) -> String {
    match lines {
        [_] => returns_on_lines(lines),
        _ => format!(
            "whichever `return` ({}) runs",
            returns_on_lines(lines).trim_start_matches("the `return` on ")
        ),
    }
}

/// What a scope end said to happen at a `return` adds when a `?` before
/// it may return first (#1044): " (or at the `?` on line 4, if that
/// returns first)". Empty without any.
fn or_at_tries(lines: &[usize]) -> String {
    let on = match lines.split_last() {
        None => return String::new(),
        Some((last, [])) => format!("line {}", last),
        Some((last, init)) => {
            let init: Vec<String> = init.iter().map(|l| l.to_string()).collect();
            format!("line {} or {}", init.join(", "), last)
        }
    };
    let which = if lines.len() == 1 { "that returns" } else { "one of them returns" };
    format!(" (or at the `?` on {on}, if {which} first)")
}

/// A scope end that `return`s directly in a loop body come before
/// (#1020), whose drops aren't drawn on their own rows. `title` is what
/// the dot says otherwise. A variable the loop body declared never gets
/// here on a path through the body (`always`): it goes out of scope at
/// the `return` (or at an exit drawn with its own drops), so the text
/// says so; likewise any variable at a scope end after a `loop` that
/// nothing breaks out of, which the code never reaches (#1041). One
/// declared before the loop (`maybe`) is dropped at the `return` if that
/// runs: said when this dot drops something (`drops`). A `?` that may
/// return before the `return` (`tries`) is named too (#1044).
pub fn event_dot_scope_end_after_loop_return(title: &str, early: &EarlyReturns, drops: bool) -> String {
    let mut out = title.to_owned();
    if !early.always.is_empty() {
        let at = format!("goes out of scope at {}{}", whichever_return(&early.always), or_at_tries(&early.tries));
        out = if out.contains("goes out of scope at the end of the block") {
            out.replacen("goes out of scope at the end of the block", &at, 1)
        } else if out.contains("goes out of scope") {
            out.replacen("goes out of scope", &at, 1)
        } else {
            format!("{}. This happens at {}{}", out.trim_end_matches('.'), whichever_return(&early.always), or_at_tries(&early.tries))
        };
        out = out.replace(" here ", " there ");
    }
    if drops && !early.maybe.is_empty() {
        if !out.ends_with('.') {
            out.push('.');
        }
        out.push_str(&format!(" If {} runs first, this happens there instead.", returns_on_lines(&early.maybe)));
    }
    out
}

/// The end of a column at the closing `}` of a `loop` that nothing
/// breaks out of (#1057): the code never gets past it, but the variable
/// isn't dropped here. It is still in scope (and an owner still owns its
/// resource) on every path that keeps looping, and leaves only where the
/// loop is left: at the exits drawn above it (`return`, `?`, a panic),
/// or never. `owns`: it holds a resource that would be dropped; `moved`:
/// the loop moves it, at one of those exits.
pub fn event_dot_loop_runs_on(my_name: &str, owns: bool, exits: LoopExits, moved: bool) -> String {
    let n = styled_name_html(my_name);
    let head = if owns {
        format!("{n} is still alive while the loop keeps running")
    } else {
        format!("{n} is still in scope while the loop keeps running")
    };
    match (exits, owns) {
        (LoopExits::Dropping, true) if moved => format!("{head}; it's moved or dropped only at the exits above"),
        (LoopExits::Dropping, true) => format!("{head}; it's dropped only at the exits above"),
        (LoopExits::Dropping, false) => format!("{head}; it goes out of scope only at the exits above"),
        (LoopExits::None, true) => format!("{head}; this loop never ends, so {n} is never dropped"),
        (LoopExits::None, false) => format!("{head}; this loop never ends, so {n} never goes out of scope"),
        (LoopExits::Other, _) => head,
    }
}

/// A scope end after the resource was moved out on every path that
/// reaches it: there is nothing left to drop.
pub fn event_dot_no_resource_dropped_suffix() -> String {
    ". No resource is dropped.".to_owned()
}

pub fn runtime_drop_flag() -> &'static str {
    " Rust tracks this with a runtime drop flag."
}

/// A scope end that drops the column's resource; `drop_note` is the
/// column's own addition (see `ResourceAccessPoint::drop_note`).
pub fn event_dot_resource_dropped_suffix(drop_note: &str) -> String {
    format!(". Its resource is dropped{}.", drop_note)
}

/// What a closure does with a variable it mentions, as the verb the
/// capture list names it by.
pub fn capture_verb_moved() -> &'static str { "moved" }
pub fn capture_verb_copied() -> &'static str { "copied" }
pub fn capture_verb_immutably_borrowed() -> &'static str { "immutably borrowed" }
pub fn capture_verb_mutably_borrowed() -> &'static str { "mutably borrowed" }
pub fn capture_verb_immutably_reborrowed() -> &'static str { "immutably reborrowed" }
pub fn capture_verb_mutably_reborrowed() -> &'static str { "mutably reborrowed" }

/// The title of the line drawn while a reference column is live and can
/// write (`mutable`) or only read what it points to.
pub fn ref_line_holds_reference(styled_name: &str, mutable: bool) -> String {
    if mutable {
        format!("{} holds a mutable reference", styled_name)
    } else {
        format!("{} holds a reference", styled_name)
    }
}

/// The title of the line drawn while a reference column is live and its
/// referent can't be written through it.
pub fn ref_line_holds_immutable_reference(styled_name: &str) -> String {
    format!("{} holds an immutable reference", styled_name)
}

/// What `n` in `let n = r?;` holds, by the kind of column `n` is (#652).
pub enum TryHolds { MutRef, Ref, CopyOwner, Plain, Resource }

pub fn acquire_from_try_holds(kind: TryHolds) -> &'static str {
    match kind {
        TryHolds::MutRef => "is bound to the mutable reference",
        TryHolds::Ref => "is bound to the immutable reference",
        TryHolds::CopyOwner => "is initialized with the value",
        TryHolds::Plain => "is bound to the value",
        TryHolds::Resource => "acquires ownership of the resource",
    }
}

#[cfg(test)]
mod escape_tooltip_attrs_tests {
    use super::escape_tooltip_attrs;

    #[test]
    fn bare_ampersand_and_lt_in_a_tooltip_attribute_are_escaped() {
        let svg = r#"<g data-tooltip-text="at the end of this `&&` / `||` operand a<b"/>"#;
        assert_eq!(
            escape_tooltip_attrs(svg),
            r#"<g data-tooltip-text="at the end of this `&amp;&amp;` / `||` operand a&lt;b"/>"#
        );
    }

    #[test]
    fn existing_entities_and_other_attributes_are_untouched() {
        let svg = r#"<g d="a&b" data-tooltip-text="&lt;span&gt;x&amp;lt;&amp;amp;&#38;&#x26; & &x"/>"#;
        assert_eq!(
            escape_tooltip_attrs(svg),
            r#"<g d="a&b" data-tooltip-text="&lt;span&gt;x&amp;lt;&amp;amp;&#38;&#x26; &amp; &amp;x"/>"#
        );
    }
}

// A variable in scope at a call to `process::exit` / `abort` (#1172):
// the process ends there and runs no destructors. `owns`: whether it
// holds a value that needs dropping (`Some(false)`: nothing to drop;
// `None`: it may hold one, or only part of one).
pub fn event_dot_process_exit(name: &String, owns: Option<bool>, exit: &NoDropExit) -> String {
    let call = format!("`{}`", exit.call);
    // A function of the user's that never returns (#1553).
    match (exit.how, owns) {
        (NeverReturns::Exits, _) => {}
        (NeverReturns::Spins, Some(true)) => return format!(
            "{0} never returns: it loops forever, so the code after it never runs and {1}'s resource is never dropped",
            call, styled_name_html(name)
        ),
        (NeverReturns::Spins, None) => return format!(
            "{0} never returns: it loops forever, so the code after it never runs and whatever {1} still holds is never dropped",
            call, styled_name_html(name)
        ),
        (NeverReturns::Spins, Some(false)) => return format!(
            "{0} never returns: it loops forever, so the code after it never runs. {1} holds no resource to drop",
            call, styled_name_html(name)
        ),
        (NeverReturns::Unknown, Some(true)) => return format!(
            "{0} never returns. If it panics, the unwinding drops {1}'s resource here; if it loops forever or ends the program instead, {1}'s resource is never dropped",
            call, styled_name_html(name)
        ),
        (NeverReturns::Unknown, None) => return format!(
            "{0} never returns. If it panics, the unwinding drops whatever {1} still holds here; if it loops forever or ends the program instead, that's never dropped",
            call, styled_name_html(name)
        ),
        (NeverReturns::Unknown, Some(false)) => return format!(
            "{0} never returns, so the code after it never runs. {1} holds no resource to drop",
            call, styled_name_html(name)
        ),
    }
    match owns {
        Some(true) => format!(
            "{0} ends the program here without running any destructor: {1}'s resource is never dropped",
            call, styled_name_html(name)
        ),
        None => format!(
            "{0} ends the program here without running any destructor: whatever {1} still holds is never dropped",
            call, styled_name_html(name)
        ),
        Some(false) => format!(
            "{0} ends the program here. {1} holds no resource to drop",
            call, styled_name_html(name)
        ),
    }
}

pub const UNREACHED_TRANSFER: &str = "Rust checks this transfer assuming the preceding calls return. A preceding closure call never returns, so the transfer never runs.";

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
pub fn approx_note_loop(declares: bool, at_most_once: bool, constant_pruned_backedge: bool) -> String {
    if at_most_once && constant_pruned_backedge {
        let fresh = if declares { " The variables declared inside it are new on each pass." } else { "" };
        format!("(RustViz draws one pass through this loop. Its body runs at most once.{fresh})")
    } else if at_most_once && declares {
        "(RustViz draws one pass through this loop, which may not run at all. The variables declared inside it are new on each pass.)".to_owned()
    } else if at_most_once {
        "(RustViz draws one pass through this loop, which may not run at all.)".to_owned()
    } else if declares {
        "(RustViz draws one pass through this loop, which may run many times; the variables declared inside it are new on each pass.)".to_owned()
    } else {
        "(RustViz draws one pass through this loop, which may run many times.)".to_owned()
    }
}

// A `loop` (or an irrefutable `while let`) no back edge of which runs:
// every pass leaves it, so the pass drawn is all of it.
pub fn approx_note_loop_once() -> String {
    "(RustViz draws one pass through this loop, and it never runs a second: every path through its body leaves the loop.)".to_owned()
}

/// Why a region never runs (`facts::notes::DeadCause`), with its panel row.
pub enum DeadWhy { Pattern(Option<usize>), Constant(Option<usize>, bool), Unknown }

// On the strokes beside code that never runs (answer 4, N2): rows `lo`
// to `hi` (panel lines) are checked by the borrow checker but no path
// that runs reaches them. `None`: the code just below the stroke (which
// names no row past its own).
// `within`: the function or closure the code is in, where another one's
// code shares its rows.
pub fn note_dead_region(rows: Option<(usize, usize)>, why: DeadWhy, within: Option<&str>) -> String {
    let code = match rows {
        Some((lo, hi)) if lo == hi => format!("the code on L{lo}"),
        Some((lo, hi)) => format!("the code from L{lo} to L{hi}"),
        None => "the code just below this".to_owned(),
    };
    let code = match within {
        Some(body) => format!("In {body}, {code}"),
        None => format!("T{}", &code[1..]),
    };
    let why = match why {
        DeadWhy::Pattern(Some(row)) => format!(": the pattern at L{row} always matches"),
        DeadWhy::Pattern(None) => ": the pattern before it always matches".to_owned(),
        DeadWhy::Constant(Some(row), value) => format!(": the condition at L{row} is always `{value}`"),
        DeadWhy::Constant(None, value) => format!(": the condition before it is always `{value}`"),
        DeadWhy::Unknown => String::new(),
    };
    format!("{code} never runs{why}. The borrow checker still checks it as if it could run.")
}

// On the marks at a join only the borrow checker reaches, where no code
// that never runs is drawn beside it (N2): the path into it never runs.
pub fn note_checked_join(why: DeadWhy) -> String {
    match why {
        DeadWhy::Constant(Some(row), value) => format!("The path on which the condition at L{row} is `{}` never runs: the condition is always `{value}`. The borrow checker still checks that path as if it could run.", !value),
        DeadWhy::Pattern(Some(row)) => format!("The path on which the pattern at L{row} fails never runs: it always matches. The borrow checker still checks that path as if it could run."),
        _ => "The borrow checker also checks a path that reaches this point but never runs.".to_owned(),
    }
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
// shows no borrow.
pub fn approx_note_raw_cast(name: &str, lender: &str) -> String {
    format!(
        "({0} is a raw pointer to {1}; RustViz doesn't draw raw pointers as borrows, so {1}'s column shows nothing here.)",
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

#[cfg(test)]
mod still_borrowed_with_lend_tests {
    use super::*;

    fn n(s: &str) -> String { s.to_owned() }

    #[test]
    fn the_lend_to_a_named_holder_folds_into_the_end() {
        let still = event_dot_reacquire_still_borrowed(&n("v"), &n("third"), &[n("x")], false, false, false);
        let lend = event_dot_static_lend(&n("v"), &n("x"), false, false);
        let merged = still_borrowed_with_lend(&still, &lend).unwrap();
        assert_eq!(merged, format!("{still}; {} is read-only while the borrow is live", styled_name_html("v")));
        // Two holders, both lent on the dot: one line, the clause once.
        let still2 = event_dot_reacquire_still_borrowed(&n("v"), &n("third"), &[n("x"), n("y")], false, false, false);
        let once = still_borrowed_with_lend(&still2, &lend).unwrap();
        let twice = still_borrowed_with_lend(&once, &event_dot_static_lend(&n("v"), &n("y"), false, false)).unwrap();
        assert_eq!(once, twice);
    }

    #[test]
    fn a_lend_to_someone_else_or_of_another_kind_stays() {
        let still = event_dot_reacquire_still_borrowed(&n("v"), &n("third"), &[n("x")], false, false, false);
        assert!(still_borrowed_with_lend(&still, &event_dot_static_lend(&n("v"), &n("z"), false, false)).is_none());
        assert!(still_borrowed_with_lend(&still, &event_dot_mut_lend(&n("v"), &n("x"), false)).is_none());
        assert!(still_borrowed_with_lend(&still, &event_dot_static_lend(&n("w"), &n("x"), false, false)).is_none());
    }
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
            ResultProjection::Element { offset: Some(offset), from_end: true } => format!("element {offset} from the end of {value}"),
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
