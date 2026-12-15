//! Move paths for a single observed binding. Bits are leaves of a
//! complete tuple, fixed array or local struct layout. A subtree we do not
//! decompose is atomic: moving a part loses the entire leaf, writing
//! only a part cannot reestablish it. Never mix masks at a join.
use super::*;

pub(super) struct Layout {
    pub(super) all: u64,
    want: u64,
    effects: BTreeMap<Loc, (u64, u64, u64)>,
}

fn fields(path: &str) -> Option<Vec<usize>> {
    if path == "_" {
        return Some(Vec::new());
    }
    path.strip_prefix("_.")?
        .split('.')
        .map(|f| f.parse().ok())
        .collect()
}

impl Layout {
    pub(super) fn new(m: &Mir, local: u32, want: &[usize]) -> Option<Self> {
        if !m.parts.contains(&local) || !m.layouts.contains(&local) {
            return None;
        }
        let paths: Vec<_> = m
            .components
            .keys()
            .filter(|k| k.0 == local)
            .map(|k| &k.1)
            .collect();
        let leaves: Vec<_> = paths
            .iter()
            .filter(|p| !paths.iter().any(|q| q.len() > p.len() && q.starts_with(p)))
            .collect();
        if leaves.is_empty() || leaves.len() > 64 {
            return None;
        }
        let mask = |p: &[usize], loss: bool| {
            leaves
                .iter()
                .enumerate()
                .filter_map(|(i, q)| {
                    (q.starts_with(p) || loss && p.starts_with(q)).then_some(1u64 << i)
                })
                .fold(0, |a, b| a | b)
        };
        let all = mask(&[], false);
        let want = mask(want, false);
        if want == 0 {
            return None;
        }
        let mut effects = BTreeMap::new();
        for (&at, step) in &m.steps {
            let mut lost = 0;
            let mut set = 0;
            let mut returned = 0;
            for (_, role, path) in step.parts.iter().filter(|(l, _, _)| *l == local) {
                let path = fields(path);
                match role.as_str() {
                    "Move" | "Drop" => lost |= path.map_or(all, |p| mask(&p, true)),
                    "Store" => set |= path.map_or(0, |p| mask(&p, false)),
                    "Call" => returned |= path.map_or(0, |p| mask(&p, false)),
                    _ => return None,
                }
            }
            // A new lifetime of the stack slot must not inherit flags
            // from an earlier iteration. Only an actual write sets bits.
            if step.defs.contains(&local)
                && !step
                    .operands
                    .iter()
                    .any(|(l, r, _)| *l == local && matches!(r.as_str(), "Store" | "Call"))
            {
                lost = all;
            }
            if (lost, set, returned) != (0, 0, 0) {
                effects.insert(at, (lost, set, returned));
            }
        }
        Some(Self { all, want, effects })
    }

    pub(super) fn apply(&self, at: Loc, st: &mut State, normal: bool) {
        let Some(&(lost, set, returned)) = self.effects.get(&at) else {
            return;
        };
        if normal {
            st.initialized |= returned;
        } else {
            st.initialized = (st.initialized & !lost) | set;
        }
        st.live = st.initialized & self.want == self.want;
    }
}

// Installing an enclosing value sets its fields as well. A write
// to a sibling, a downcast, or a store through a pointer never does.
pub(super) fn installs(s: &Step, l: u32, role: &str, target: &[usize]) -> bool {
    s.parts.iter().any(|(v, k, path)| {
        *v == l && role == k && fields(path).is_some_and(|p| target.starts_with(&p))
    })
}

// A store following a Drop is a replacement only for the place the
// terminator itself drops. Cleanup stores are not normal predecessors.
pub(super) fn replacement(
    g: &Graph<'_>,
    c: &Claim,
    at: Loc,
    text: &str,
    slot: &str,
) -> Option<String> {
    let l = c.subject.binding;
    let m = &g.b.mir;
    let path = &c.subject.fields;
    let step = &m.steps[&at];
    let exact = |s: &Step, role: &str| {
        s.parts
            .iter()
            .any(|(v, r, p)| *v == l && r == role && fields(p).as_ref() == Some(path))
    };
    if at.1 != 0 || !exact(step, "Store") {
        return None;
    }
    let mut prev = g.edges.values().filter(|(_, next)| next.contains(&at));
    let &(drop, _) = prev.next()?;
    if prev.next().is_some() {
        return None;
    }
    let before = &m.steps[&drop];
    if before.flag != "replace" || !exact(before, "Drop") {
        return None;
    }
    let (runtime, flag) = before.elaborated?;
    let lead = format!("{slot} acquires ownership of a new resource");
    if flag {
        if text
            != format!(
                "{lead}. Its previous resource is dropped here if it still holds it. Rust tracks this with a runtime drop flag"
            )
        {
            return None;
        }
    } else {
        if text != format!("{lead}; its previous resource is dropped") {
            return None;
        }
        let obs = Obs {
            start: Cut {
                at: drop,
                phase: Phase::Before,
                via: None,
            },
            stops: vec![],
            avoid: vec![],
            arms: vec![],
            drawn: false,
        };
        binding::initialized(g, c, &[obs], l)?;
    }
    Some(format!(
        "{} {} -> {} {} (runtime bb{runtime}, guarded={flag})",
        fmt(drop),
        before.stmt,
        fmt(at),
        step.stmt
    ))
}

/// A folded replacement with separate operand and store occurrences.
/// Check the drop of the exact previous value, and the incoming value
/// crossing that drop in a fresh unnamed local. Without both proofs
/// the whole explanation remains unverified.
pub(super) fn incoming(
    g: &Graph<'_>,
    c: &Claim,
    r: &surface::Record,
    slot: &str,
    text: &str,
    at: Loc,
) -> Option<String> {
    let m = &g.b.mir;
    let mut points = Vec::new();
    for claim in &r.claims {
        let observations = witness::parse(&claim.witness)?;
        let [o] = observations.as_slice() else {
            return None;
        };
        let p = o.start.at;
        if o.start.phase != Phase::AfterNormal
            || o.start.via.is_some()
            || !g.valid(o)
            || claim.marks != [format!("Operand({})", fmt(p))]
        {
            return None;
        }
        points.push(p);
    }
    let root = c.subject.binding;
    let target = |p: Loc| installs(&m.steps[&p], root, "Store", &c.subject.fields);
    let (src, dst) = match (target(points[0]), target(points[1])) {
        (true, false) => (points[1], points[0]),
        (false, true) => (points[0], points[1]),
        _ => return None,
    };
    let tmp = operand(&m.steps[&src], "Store")?;
    let [input] = m.steps[&dst].inputs.as_slice() else {
        return None;
    };
    let (drop, edges) = &g.edges[&src.0];
    if tmp <= m.args
        || m.bindings.contains_key(&tmp)
        || m.exposed.contains_key(&tmp)
        || *drop != (src.0, src.1 + 1)
        || edges.as_slice() != [dst]
        || input.local != tmp
        || input.mode != "move"
        || input.path != "_"
        || m.steps[&dst].operation != "use"
        || !fam1::reaches(g, 0, src.0, None)
        || m.steps[drop].operands.iter().any(|(v, _, _)| *v == tmp)
    {
        return None;
    }
    let previous = replacement(g, c, dst, text, slot)?;
    if at == dst {
        Some(previous)
    } else if at == src {
        Some(format!(
            "{} {} -> {} {} via _{tmp}",
            fmt(src),
            m.steps[&src].stmt,
            fmt(dst),
            m.steps[&dst].stmt
        ))
    } else {
        None
    }
}
