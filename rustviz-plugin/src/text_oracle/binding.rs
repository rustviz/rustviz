//! Properties of a binding, independent of the particular value or
//! loan it carries. Never infer initialization from a type or a name.
use super::*;

pub(super) fn monitors_initialization(c: &Claim) -> bool {
    matches!(
        c.template.as_str(),
        "binding.holds" | "binding.drop" | "binding.join" | "binding.bracket" | "binding.lent"
    )
}

/// Drop and field-drop claims describe modeled normal completion. In
/// particular they assume earlier destructors return normally. A destructor
/// that calls process::exit can prevent a later field from being dropped.
pub(super) fn judge(
    g: &Graph<'_>,
    c: &Claim,
    obs: &[Obs],
    r: &surface::Record,
    slot: &str,
) -> Verdict {
    prove(g, c, obs, r, slot).map_or(Verdict::Skip("unproved binding"), Verdict::Pass)
}

fn prove(g: &Graph<'_>, c: &Claim, obs: &[Obs], r: &surface::Record, slot: &str) -> Option<String> {
    let m = &g.b.mir;
    let l = c.subject.binding;
    let binding = m.bindings.get(&l)?;
    let name = m.numbered.get(&l).or_else(|| m.names.get(&l))?;
    let projected = !c.subject.fields.is_empty();
    let (suffix, copy, resource) = if projected {
        if !matches!(
            c.template.as_str(),
            "binding.holds"
                | "binding.lent"
                | "binding.install"
                | "binding.fork"
                | "binding.join"
                | "binding.scope"
                | "binding.drop"
        ) {
            return None;
        }
        let (suffix, copy, resource) = m.components.get(&(l, c.subject.fields.clone()))?;
        (suffix.as_str(), *copy, *resource)
    } else {
        ("", binding.copy, binding.resource)
    };
    let qualified_ok = if r.qualifier.is_empty() {
        c.stated.force == "Universal" && c.stated.asserted.is_empty()
    } else {
        matches!(
            c.template.as_str(),
            "binding.install"
                | "binding.consume"
                | "binding.scope"
                | "binding.drop"
                | "binding.last"
        ) && r.qualifier_range.is_some()
            && c.stated.force == "Conditional"
            && !c.stated.asserted.is_empty()
            && matches!(obs, [o] if borrowing::qualified(g, o.start.at, &r.qualifier))
    };
    if c.template != "binding.format" && format!("{name}{suffix}") != slot
        || !qualified_ok
        || !obs.iter().all(|o| g.valid(o))
    {
        return None;
    }
    let t = r.text.strip_suffix('.').unwrap_or(&r.text);
    if monitors_initialization(c) {
        let mut monitored = l;
        if c.template == "binding.lent" {
            let issue = witness::loc(c.subject.issue.as_deref()?)?;
            monitored = lent(g, issue, l, slot, obs, t)?;
        } else if c.template == "binding.join" {
            let [o] = obs else { return None };
            let at = o.start.at;
            let state = if obligations::bundle(r, slot) {
                obligations::assigned(t, slot)?
            } else {
                t
            };
            let what = state.strip_prefix(&format!(
                "On every path that reaches this point, {slot} holds "
            ))?;
            if o.start.phase != Phase::Before
                || o.start.via.is_some()
                || c.marks != [format!("Operand({})", fmt(at))]
                || !(what == "a value"
                    || resource && what == "a resource"
                    || !projected
                        && m.refs.contains(&l)
                        && what
                            == if m.mutable.contains(&l) {
                                "a mutable reference"
                            } else {
                                "a shared reference"
                            })
            {
                return None;
            }
        } else if c.template == "binding.drop" {
            let [o] = obs else { return None };
            let at = o.start.at;
            let step = &m.steps[&at];
            let suffix = if projected {
                format!(" as part of {name}")
            } else {
                String::new()
            };
            if (!resource && (projected || !m.needs_drop.contains(&l)))
                || o.start.phase != Phase::At
                || o.start.via.is_some()
                || c.marks != [format!("Operand({})", fmt(at))]
                || operand(step, "Drop") != Some(l)
                || step.flag == "replace"
                || !ends_storage(g, l, at)
            {
                return None;
            }
            // Conditional drops need a real runtime test for *this*
            // place. An enclosing aggregate's or sibling's flag won't do.
            if t == format!("On this path, any initialized value still held by {slot} is dropped here")
                || resource && t == format!("{slot} goes out of scope. Any initialized resource still held here is dropped; a runtime drop flag allows the drop only if a value remains initialized") {
                let block = if projected {
                    *step.guarded_fields.get(&c.subject.fields)?
                } else {
                    step.elaborated.filter(|(_, flag)| *flag)?.0
                };
                return fam1::reaches(g, 0, at.0, None)
                    .then(|| format!("{} {} guarded at runtime bb{block}", fmt(at), step.stmt));
            }
            let text = if projected { t } else { without_contents(m, l, t) };
            if text != format!("{slot} goes out of scope. Its value is dropped{suffix}")
                && !(resource && text == format!("{slot} goes out of scope. Its resource is dropped{suffix}")) {
                return None;
            }
        } else if c.template == "binding.bracket" || m.refs.contains(&l) {
            reference(g, l, slot, obs, t, c.template == "binding.bracket")?;
        } else if t != format!("{slot} holds a value")
            && !(copy && t == format!("{slot} holds a copyable value"))
            && !(projected && resource && t == format!("{slot} is the owner of the resource"))
        {
            return None;
        }
        return initialized(g, c, obs, monitored);
    }
    let [o] = obs else { return None };
    let at = o.start.at;
    if o.start.via.is_some() || c.marks != [format!("Operand({})", fmt(at))] {
        return None;
    }
    if c.template == "binding.fork" {
        let id = c.subject.fork?;
        let s = &m.steps[&at];
        return (o.start.phase == Phase::At && s.fork == Some(id)
            && t == format!("{slot} has a separate timeline path for each branch of this conditional")
            && g.switches.contains_key(&at) && g.edges.get(&at.0)?.1.len() == 2
            && fam1::reaches(g, 0, at.0, None)
            && r.drawn_fork == Some((c.body, id)))
            .then(|| format!("{} {} binary split with both strokes", fmt(at), s.stmt));
    }
    if c.template == "binding.consume" && o.start.phase == Phase::At && !copy {
        return movement::consume(g, at, l, slot, t, resource);
    }
    if c.template == "binding.last" {
        // A holder endpoint can be folded into another event. Require a
        // real operand at this cut, an identified reference (if any),
        // and the full existing last-use walk including indirect reads.
        let s = &m.steps[&at];
        let reference = m.refs.contains(&l);
        let what = if reference { "reference" } else { "value" };
        if o.start.phase != Phase::At
            || t != format!("This is the last use of this {what} in {slot} on this path")
            || m.exposed.contains_key(&l)
            || g.b.fake_reads.contains(&at)
            || !s.operands.iter().any(|(v, k, _)| {
                *v == l && matches!(k.as_str(), "Copy" | "Move" | "Borrow" | "SharedBorrow")
            })
            || reference
                && !m.input_refs.contains(&l)
                && !c
                    .subject
                    .issue
                    .as_deref()
                    .and_then(witness::loc)
                    .is_some_and(|p| m.derived.contains(&(l, p))
                        || epochs::arrives(g, l, p, &[at]).is_some())
        {
            return None;
        }
        let scope = if r.qualifier.is_empty() {
            Scope::default()
        } else {
            g.scope(&r.qualifier, false)?
        };
        let mut result = Results::default();
        g.walk(c, l, o, 0, &scope, &mut result, false)
            .ok()?;
        if result.no.is_some() || result.partition.is_some() {
            return None;
        }
        return result.yes;
    }
    if c.template == "binding.scope" {
        let s = &m.steps[&at];
        return (o.start.phase == Phase::At
            && (t == format!("{slot} goes out of scope")
                || obligations::bundle(r, slot) && r.claims[0].template == "binding.drop")
            && (s.stmt == format!("StorageDead(_{l});")
                || l <= m.args && s.flag == "return"
                || operand(s, "Drop") == Some(l)
                    && s.flag != "replace"
                    && ends_storage(g, l, at))
            && fam1::reaches(g, 0, at.0, None))
        .then(|| format!("{} {} ends storage of _{l}", fmt(at), s.stmt));
    }
    if c.template == "binding.format" && o.start.phase == Phase::At {
        return format_argument(g, at, l, slot, t, false).map(|(_, proof)| proof);
    }
    if c.template == "binding.install" {
        let step = &m.steps[&at];
        if resource && obligations::replacement_pair(r, slot) {
            return places::incoming(g, c, r, slot, t, at);
        }
        let store = places::installs(step, l, "Store", &c.subject.fields);
        let call =
            places::installs(step, l, "Call", &c.subject.fields) && !g.edges[&at.0].1.is_empty();
        if o.start.phase != Phase::AfterNormal
            || !(store || call)
            || !fam1::reaches(g, 0, at.0, None)
        {
            return None;
        }
        if resource && t.starts_with(&format!("{slot} acquires ownership of a new resource")) {
            return places::replacement(g, c, at, t, slot);
        }
        // No temporaries or indirect places. Verify both endpoints of the
        // same Use assignment and distinguish MIR Copy from Move.
        let transfer = || {
            let [source] = step.inputs.as_slice() else {
                return None;
            };
            let src = source.local;
            let (from, source_copy) = if movement::some_payload(m, source) {
                // Option<T> implements Copy exactly when T does.
                let base = place_name(m, src, "_")?;
                (format!("the Some payload of {base}"), m.bindings.get(&src)?.copy)
            } else {
                describe_place(m, src, &source.path)?
            };
            let mode = match (source.mode.as_str(), source_copy, copy) {
                ("copy", true, true) => "Copy",
                ("move", false, false) => "Move",
                _ => return None,
            };
            (store
                && !projected
                && step.operation == "use"
                && src != l
                && t == format!("{mode} from {from} to {slot}"))
            .then_some(())
        };
        // A list of literal copies has one distinct claim per position.
        // Check each position separately, even for repeated constants.
        if !projected && obligations::literal_elements(r, slot) {
            let index = r.claims.iter().position(|claim| claim.id == c.id)?;
            let array = if step.vec_list {
                movement::vector_array(g, at)?
            } else {
                at
            };
            let source = &m.steps[&array];
            let input = source.inputs.get(index)?;
            if source.operation != "array"
                || input.mode != "constant"
                || input.index as usize != index
                || source.inputs.len() != r.claims.len()
            {
                return None;
            }
            movement::component(g, at, l, slot, t)?;
            let literal = source.literals.get(&input.index)?;
            return Some(format!(
                "{} {} element {index} of _{l} receives {literal}",
                fmt(array),
                source.stmt
            ));
        }
        let matches = transfer().is_some()
            || (store || call && step.vec_list) && !projected && movement::component(g, at, l, slot, t).is_some()
            || store && !projected && !copy
                && t.strip_prefix("Move from the value previously taken from ")
                    .and_then(|rest| rest.strip_suffix(&format!(" to {slot}")))
                    .is_some_and(|source| movement::previous(g, at, source).is_some())
            || t == format!("{slot} is bound to a value")
            || binding.mutable && t == format!("{slot} is assigned a new value")
            || (copy && t == format!("{slot} is bound to a copyable value"))
            || (resource && t == format!("{slot} acquires ownership of a resource"))
            || (call
                && !projected
                && step.vec_macro
                && t == format!("{slot} receives the value created by vec!"))
            || (call
                && !projected
                && (t
                    .strip_prefix(&format!("{slot} receives the value returned by "))
                    .or_else(|| {
                        t.strip_prefix("Move from the value returned by ")
                            .and_then(|s| s.strip_suffix(&format!(" to {slot}")))
                            .filter(|_| !copy)
                    })
                    .is_some_and(|callee| returned(m, at, callee).is_some())))
            || t == format!("{slot} holds a value");
        return matches.then(|| {
            format!(
                "{} {} installs _{l}, Copy={copy} resource={resource}",
                fmt(at),
                step.stmt
            )
        });
    }
    if at != (0, 0) || o.start.phase != Phase::Before {
        return None;
    }
    match c.template.as_str() {
        "binding.declaration" => {
            let mode = if binding.mutable {
                "mutable"
            } else {
                "immutable"
            };
            (t == format!("{slot}, {mode}")).then(|| format!("user binding _{l} is {mode}"))
        }
        "binding.argument" if l <= m.args && !m.refs.contains(&l) => {
            let matches = (copy && t == format!("{slot} is a copy of the caller's value"))
                || (resource && t == format!("{slot} acquires ownership from the caller"))
                || t == format!("{slot} is bound to a value from the caller");
            matches.then(|| {
                format!(
                    "argument _{l} of {}, Copy={copy} resource={resource}",
                    m.args
                )
            })
        }
        _ => None,
    }
}

pub(super) fn initialized(g: &Graph<'_>, c: &Claim, obs: &[Obs], l: u32) -> Option<String> {
    let m = &g.b.mir;
    // Inline assembly can have conditionally committed outputs.
    if m.steps.values().any(|s| {
        s.operands
            .iter()
            .any(|(v, k, _)| *v == l && k == "AsmOutput")
    }) {
        return None;
    }
    let mut proof = String::new();
    for (i, o) in obs.iter().enumerate() {
        // No producer partition for these strokes. Prove the universal
        // claim on the entire observed run, requiring a positive visit.
        if let Some(p) = g.owners.as_ref().and_then(|v| {
            v.stored(g, l, o)
                .or_else(|| v.point(g, l, o))
                .or_else(|| v.prove(g, l, o))
        }) {
            proof = p;
            continue;
        }
        let mut result = Results::default();
        g.walk(c, l, o, i, &Scope::default(), &mut result, true)
            .ok()?;
        if result.no.is_some() || result.partition.is_some() {
            return None;
        }
        proof = result.yes?;
    }
    Some(format!("_{l} initialized: {proof}"))
}

// A Drop terminator alone may replace a value or be guarded by a drop
// flag after elaboration. Require a straight normal continuation to
// storage death (return for a parameter), in addition to proving a
// whole live value on every incoming execution at the Drop itself.
fn ends_storage(g: &Graph<'_>, l: u32, drop: Loc) -> bool {
    let m = &g.b.mir;
    let mut at = drop;
    let mut seen = BTreeSet::new();
    while seen.insert(at) {
        let Some(next) = g.b.succ.get(&at) else {
            return false;
        };
        let [to] = next.as_slice() else { return false };
        at = *to;
        let step = &m.steps[&at];
        if step.stmt == format!("StorageDead(_{l});") || l <= m.args && step.flag == "return" {
            return true;
        }
        if step.defs.contains(&l) || step.operands.iter().any(|(i, _, _)| *i == l) {
            return false;
        }
    }
    false
}

// A displayed field name is checked against the actual numeric
// operand projection. Do not parse words into a path.
pub(super) fn place_name(m: &Mir, l: u32, path: &str) -> Option<String> {
    describe_place(m, l, path).map(|(name, _)| name)
}

fn describe_place(m: &Mir, l: u32, path: &str) -> Option<(String, bool)> {
    let mut copy = m.bindings.get(&l)?.copy;
    let mut root = m.numbered.get(&l).or_else(|| m.names.get(&l))?.clone();
    if path != "_" {
        let fields = path
            .strip_prefix("_.")?
            .split('.')
            .map(|s| s.parse::<usize>())
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        let (suffix, field_copy, _) = m.components.get(&(l, fields))?;
        root.push_str(suffix);
        copy = *field_copy;
    }
    Some((root, copy))
}

// Follow the actual formatting argument backwards, including the field
// number in the tuple of borrowed operands. Other format constructors
// between packing and projection are ordinary single-predecessor calls.
pub(super) fn format_argument(
    g: &Graph<'_>,
    at: Loc,
    local: u32,
    slot: &str,
    t: &str,
    implicit_borrow: bool,
) -> Option<(Loc, String)> {
    let m = &g.b.mir;
    let call = &m.steps[&at];
    let mac = call.format_macro.as_ref()?;
    let [arg] = call.inputs.as_slice() else {
        return None;
    };
    let wording = if implicit_borrow {
        let first =
            format!("{mac}! borrows {slot} for formatting through an implicit shared reference");
        t == first || t == format!("{first}, so {slot} isn't moved")
    } else {
        t == format!("A shared reference to {slot} is passed to {mac}!")
    };
    if !wording
        || !call.operation.starts_with("call:core::fmt::rt::Argument::")
        || arg.path != "_"
        || arg.ty != "shared"
        || !fam1::reaches(g, 0, at.0, None)
    {
        return None;
    }
    // Reject joins, indirect writes and escaping temporaries. Each
    // definition has to be the most recent whole store on this path.
    let mut p = at;
    let mut remaining = 512;
    let mut definition = |temp| {
        if m.exposed.contains_key(&temp) {
            return None;
        }
        while remaining > 0 {
            remaining -= 1;
            p = if p.1 > 0 {
                (p.0, p.1 - 1)
            } else {
                if p.0 == 0 || g.joins.contains(&p) {
                    return None;
                }
                g.edges.values().find(|(_, succ)| succ.contains(&p))?.0
            };
            let s = &m.steps[&p];
            if m.indirect.contains(&p)
                || s.defs.contains(&local)
                || s.operands.iter().any(|(l, k, _)| {
                    (*l == temp || *l == local) && matches!(k.as_str(), "Move" | "Drop")
                })
            {
                return None;
            }
            if s.defs.contains(&temp) {
                return (operand(s, "Store") == Some(temp)).then_some((p, s));
            }
        }
        None
    };
    let (read, projection) = definition(arg.local)?;
    let [field] = projection.inputs.as_slice() else {
        return None;
    };
    if !projection.direct_ref || projection.operation != "ref" || field.mode != "shared" {
        return None;
    }
    let index = field
        .path
        .strip_prefix("_.")?
        .strip_suffix('*')?
        .parse::<usize>()
        .ok()?;
    let (pack, tuple) = definition(field.local)?;
    if tuple.operation != "aggregate" {
        return None;
    }
    let item = tuple.inputs.iter().find(|i| i.index == index)?;
    if item.path != "_" || item.mode != "move" {
        return None;
    }
    let (issue, borrow) = definition(item.local)?;
    let [source] = borrow.inputs.as_slice() else {
        return None;
    };
    if !borrow.direct_ref
        || borrow.operation != "ref"
        || source.mode != "shared"
        || source.local != local
        || place_name(m, local, &source.path)? != slot
        || !m.derived.contains(&(item.local, issue))
    {
        return None;
    }
    Some((
        issue,
        format!(
            "{} {} -> {} field {index} -> {} {} -> {} {mac}!",
            fmt(issue),
            borrow.stmt,
            fmt(pack),
            fmt(read),
            projection.stmt,
            fmt(at)
        ),
    ))
}

// The stronger read/write title also requires an exclusive reference.
// Allow the definition and ordinary data access only. Reject any
// reborrow (including a shared one through *r), exposure, move or
// closure capture that can precede a stop, even on a previous lap.
pub(super) fn exclusive(g: &Graph<'_>, l: u32, obs: &[Obs]) -> Option<()> {
    for o in obs {
        let [stop] = o.stops.as_slice() else {
            return None;
        };
        if stop.via.is_some() || stop.phase != Phase::Before {
            return None;
        }
        for (&at, s) in &g.b.mir.steps {
            if !s
                .operands
                .iter()
                .any(|(v, k, _)| *v == l && !matches!(k.as_str(), "Store" | "Copy" | "Inspect"))
            {
                continue;
            }
            let bb = stop.at.0;
            if at.0 == bb && at < stop.at
                || g.edges
                    .get(&at.0)?
                    .1
                    .iter()
                    .any(|p| fam1::reaches(g, p.0, bb, None))
            {
                return None;
            }
        }
    }
    Some(())
}

// A bracket describes the reference itself. Being initialized is not
// evidence that a local loan is still live.
fn reference(
    g: &Graph<'_>,
    l: u32,
    slot: &str,
    obs: &[Obs],
    text: &str,
    bracket: bool,
) -> Option<()> {
    let b = g.b;
    let m = &b.mir;
    if !m.refs.contains(&l) || m.exposed.contains_key(&l) {
        return None;
    }
    let mutable = m.mutable.contains(&l);
    let prefix = if bracket {
        if mutable {
            format!("{slot} holds a mutable reference")
        } else {
            format!("{slot} holds an immutable reference")
        }
    } else {
        let target = if *m.targets.get(&l)? {
            "resource"
        } else {
            "value"
        };
        if mutable {
            exclusive(g, l, obs)?;
            let shared_slot = m
                .ref_types
                .get(&l)
                .is_some_and(|ty| ty.starts_with("&mut &") && !ty.starts_with("&mut &mut "));
            if shared_slot {
                format!("{slot} mutably borrows a shared reference. You can replace *{slot}, but direct assignment to **{slot} is forbidden")
            } else {
                format!("{slot} holds a mutable reference; it can read and write the borrowed {target}")
            }
        } else {
            format!("{slot} holds an immutable reference; it can read the borrowed {target}")
        }
    };
    let kind = if mutable { "mutable" } else { "shared" };
    // Bare type/capability captions do not assert a particular
    // origin. Initialization and (for writes) exclusivity still apply.
    if text == prefix {
        return Some(());
    }
    let expected = text.strip_prefix(&format!("{prefix}. {slot} is a {kind} reference to "))?;
    let fixed = || -> Option<String> {
        let root = if l <= m.args && m.input_refs.contains(&l) {
            format!("the caller's value (initially *{slot})")
        } else {
            // A shared reference may be copied. Check the actual Use
            // operand as well as the positive, noncycling origin proof for
            // both bindings. A reborrow, coercion or function result cannot
            // stand in for a direct copy.
            let (k, loan) = b.borrows.iter().find(|(_, loan)| {
            if !m.derived.contains(&(l, loan.at)) { return false; }
            let Some(holder) = operand(&m.steps[&loan.at], "Store") else {return false};
            holder == l || !mutable && m.derived.contains(&(holder, loan.at)) && m.steps.values().any(|step| {
                step.operation == "use" && operand(step, "Store") == Some(l)
                    && matches!(step.inputs.as_slice(), [i] if i.mode == "copy" && i.path == "_" && i.local == holder)
            })
        })?;
            let at = loan.at;
            let s = &m.steps[&at];
            let [source] = s.inputs.as_slice() else {
                return None;
            };
            if !b.issued.contains(&(*k, at))
                || !s.direct_ref
                || s.operation != "ref"
                || loan.base != Some(source.local)
                || !m.bindings.contains_key(&source.local)
                || source.mode != if mutable { "mut" } else { "shared" }
            {
                return None;
            }
            live_loan(g, obs, *k, at)?;
            place_name(m, source.local, &source.path)?
        };
        Some(root)
    };
    if fixed().as_deref() == Some(expected) {
        return Some(());
    }
    epochs::proves(g, l, expected, obs, None)
}

// Prove the common lender titles from a user binding installed by an
// actual & or &mut. The monitor then checks the *holder*, so a moved
// reference cannot be credited to its former binding.
fn lent(g: &Graph<'_>, issue: Loc, root: u32, slot: &str, obs: &[Obs], text: &str) -> Option<u32> {
    let b = g.b;
    let m = &b.mir;
    let step = m.steps.get(&issue)?;
    let holder = operand(step, "Store")?;
    let [source] = step.inputs.as_slice() else {
        return None;
    };
    let mutable = m.mutable.contains(&holder);
    if !step.direct_ref
        || step.operation != "ref"
        || place_name(m, root, &source.path)? != slot
        || source.local != root
        || source.mode != if mutable { "mut" } else { "shared" }
        || m.exposed.contains_key(&holder)
        || !m.bindings.contains_key(&holder)
        || m.refs.contains(&root)
    {
        return None;
    }
    let (&k, _) = b.borrows.iter().find(|(k, loan)| {
        loan.at == issue && loan.base == Some(root) && b.issued.contains(&(**k, issue))
    })?;
    let h = m.numbered.get(&holder).or_else(|| m.names.get(&holder))?;
    let noun = if *m.targets.get(&holder)? {
        "resource"
    } else {
        "value"
    };
    let expected = if mutable {
        format!("{slot}'s {noun} is mutably borrowed by {h}; {slot} can't be used until the borrow ends")
    } else {
        format!(
            "{slot}'s {noun} is being shared by one or more variables. {h} holds a shared borrow"
        )
    };
    if text != expected {
        return None;
    }
    if m.derived.contains(&(holder, issue)) {
        live_loan(g, obs, k, issue)?;
    } else {
        epochs::proves(g, holder, slot, obs, Some(issue))?;
    }
    Some(holder)
}

// Require uninterrupted NLL coverage from the issue up to and across
// the stroke. Region overlap after a kill is not a reaching loan.
pub(super) fn live_loan(g: &Graph<'_>, obs: &[Obs], k: u32, issue: Loc) -> Option<()> {
    let region = g.b.regions.get(&g.b.borrows[&k].region)?;
    for o in obs {
        let [stop] = o.stops.as_slice() else {
            return None;
        };
        if stop.phase != Phase::Before || stop.via.is_some() || !fam1::covered(g, o, k) {
            return None;
        }
        // All incoming edges must carry the loan. A disconnected
        // cycle cannot establish it. Stop only at this exact issue.
        let mut todo = vec![o.start.at];
        let mut seen = BTreeSet::new();
        let mut found = false;
        while let Some(p) = todo.pop() {
            if p == issue {
                found = true;
                continue;
            }
            if !seen.insert(p) {
                continue;
            }
            if seen.len() > 512 || !region.contains(&p) || g.b.killed.contains(&(k, p)) {
                return None;
            }
            if p.1 > 0 {
                todo.push((p.0, p.1 - 1));
            } else {
                if p.0 == 0 {
                    return None;
                }
                let mut preds = g.edges.values().filter(|(_, edges)| edges.contains(&p));
                todo.push(preds.next()?.0);
                if g.joins.contains(&p) {
                    todo.extend(preds.map(|&(term, _)| term));
                }
            }
        }
        if !found {
            return None;
        }
    }
    Some(())
}

// Verify a normal call's result and the name on the same occurrence.
// Resolve a named method receiver only through a direct preparation
// in the same block. Never fold two unrelated calls with the same name.
pub(super) fn returned(m: &Mir, at: Loc, name: &str) -> Option<()> {
    let s = m.steps.get(&at)?;
    if s.constructor.as_deref() == Some(name) {
        return Some(());
    }
    if !s.method {
        return None;
    }
    let op = s.operation.strip_prefix("call:")?.rsplit("::").next()?;
    if op.is_empty() {
        return None;
    }
    if name == op {
        return Some(());
    }
    let receiver = name.strip_suffix(op)?.strip_suffix('.')?;
    let arg = s.inputs.iter().find(|x| x.index == 0)?;
    if place_name(m, arg.local, &arg.path).as_deref() == Some(receiver) {
        return Some(());
    }
    if arg.path != "_" || m.bindings.contains_key(&arg.local) || m.exposed.contains_key(&arg.local)
    {
        return None;
    }
    let (_, def) = m.steps.range((at.0, 0)..at).rev().find(|(_, step)| {
        step.defs.contains(&arg.local) || step.parts.iter().any(|(l, _, _)| *l == arg.local)
    })?;
    if operand(def, "Store") != Some(arg.local) || !matches!(def.operation.as_str(), "use" | "ref")
    {
        return None;
    }
    let [i] = def.inputs.as_slice() else {
        return None;
    };
    (place_name(m, i.local, &i.path).as_deref() == Some(receiver)).then_some(())
}

// In the normal-completion model, standard Option and Vec drop their
// owned elements. This does not imply that any element is present.
pub(super) fn without_contents<'a>(m: &Mir, local: u32, text: &'a str) -> &'a str {
    let note = match m.strings.get(&local).map(String::as_str) {
        Some("optional") => " (including the String it holds, if any)",
        Some("all") => " (including every String it holds)",
        _ => return text,
    };
    text.strip_suffix(note).unwrap_or(text)
}
