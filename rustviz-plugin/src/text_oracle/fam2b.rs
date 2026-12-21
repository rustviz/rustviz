//! Compiler-only transfer provenance. Track a single claimed source through
//! reaching definitions. Keep component positions (including constant slots)
//! separate. A reference formed from a value isn't the value itself.
use super::*;
use holders::typed::Input;

#[derive(Deserialize, Debug)]
pub(super) struct Place {
    pub local: u32,
    projection: Vec<Value>,
}
impl Place {
    fn path(&self) -> Option<String> {
        let mut path = "_".to_owned();
        for p in &self.projection {
            if p == "deref" {
                path.push('*');
            } else if let Some(n) = p["field"].as_u64() {
                path.push_str(&format!(".{n}"));
            } else if let Some(n) = p["downcast"].as_u64() {
                path.push_str(&format!("#{n}"));
            } else if let Some(n) = p["index"].as_u64() {
                path.push_str(&format!("[{n}]"));
            } else {
                return None;
            }
        }
        Some(path)
    }
}
#[derive(Deserialize, Debug)]
pub(super) enum Flow {
    Moved {
        from: Place,
        to: Option<u32>,
        part: bool,
        callee: Option<Loc>,
    },
    Copied {
        from: Place,
        to: Option<u32>,
        callee: Option<Loc>,
    },
    ClosureInit {
        local: u32,
    },
    Prepared {
        mutable: bool,
        call: Loc,
    },
    Replaced {
        call: Loc,
    },
    Derived {
        producer: Option<Loc>,
        to: u32,
        relation: Relation,
    },
    PassedByRef {
        mutable: bool,
        callee: Loc,
        arg: Option<usize>,
    },
    Captured {
        by: Loc,
        mutable: bool,
        call: Option<Loc>,
    },
    ReturnedRef {
        lender: u32,
    },
    IteratorInput {
        call: Loc,
    },
    Returned {
        producer: Option<Loc>,
        to: u32,
    },
    StoredInto {
        from: Place,
        place: Place,
        copy: bool,
        #[serde(default)]
        reborrow: bool,
    },
    WrittenThrough {
        place: u32,
        through: Option<u32>,
        indexed: bool,
    },
    Called {
        callee: Loc,
    },
}
use Flow::*;

#[derive(Deserialize, Debug, Copy, Clone)]
pub(super) enum Relation {
    Reborrow(bool),
    Through,
    Wrapped,
    Success,
    ShortCircuit(bool),
}

#[derive(Clone, Copy, PartialEq, Eq, Ord, PartialOrd, Debug, Hash)]
enum Link {
    Exact,
    Borrow,
    Other,
    Unknown,
    Independent,
    ResultItem,
    TryOperand,
    SuccessInput,
}
use Link::*;

#[derive(Default, Clone, Debug, Eq, PartialEq, Hash)]
pub(super) struct Origins {
    values: BTreeMap<(u32, String), Link>,
    pub observed: bool,
    pub called: bool,
}

pub(super) struct Query {
    pub flow: Flow,
    pub root: u32,
    pub source: String,
    pub target: String,
    pub copying: bool,
    pub holder: u32,
    pub result_payload: bool,
    pub indexed_label: bool,
    pub temporary: bool,
    pub alternate_store: bool,
    pub alternative: bool,
    pub conversion: bool,
    pub guard: bool,
}
impl Query {
    pub fn new(c: &Claim) -> Option<Self> {
        let flow: Flow = serde_json::from_value(c.subject.flow.clone()?).ok()?;
        let holder = c.subject.binding;
        let root = match flow {
            ReturnedRef { lender } => lender,
            _ => holder,
        };
        let source = match &flow {
            Moved { from, part, .. } if *part == from.projection.is_empty() => return None,
            Moved { from, .. } | Copied { from, .. } | StoredInto { from, .. } if from.local == root => from.path()?,
            Moved { .. } | Copied { .. } | StoredInto { .. } => return None,
            WrittenThrough { place, .. } if *place != root => return None,
            _ => "_".into(),
        };
        let target = match &flow {
            StoredInto { place, .. } => place.path()?,
            _ => "_".into(),
        };
        let copying = matches!(flow, Copied { .. } | StoredInto { copy: true, .. });
        Some(Self {
            flow,
            root,
            source,
            target,
            copying,
            holder,
            temporary: false,
            result_payload: false,
            indexed_label: false,
            alternate_store: false,
            alternative: false,
            conversion: false,
            guard: false,
        })
    }
    // Reaching provenance at a read. The path is rooted in the local
    // *before* the assignment. An opaque callee need not return its input.
    fn read(&self, state: &Origins, op: &Input) -> Link {
        if op.mode == "constant" {
            return Other;
        }
        if op.local == self.root && !matches!(self.flow, Returned { producer: Some(_), .. } | Derived { .. }) {
            if matches!(self.flow, WrittenThrough { .. })
                && state.values.get(&(op.local, "_".into())) == Some(&ResultItem)
            {
                return ResultItem;
            }
            if matches!(
                self.flow,
                PassedByRef { .. } | Captured { .. } | ReturnedRef { .. } | WrittenThrough { .. }
            ) {
                return Borrow;
            }
            if matches!(self.flow, Returned { producer: None, .. }) {
                return Exact;
            }
            if op.path.contains('?') {
                return Unknown;
            }
            if op.path != self.source {
                return Other;
            }
            return if op.mode == if self.copying { "copy" } else { "move" } {
                Exact
            } else {
                Other
            };
        }
        let get = |path: &str| state.values.get(&(op.local, path.to_owned())).copied();
        if matches!(
            self.flow,
            Derived {
                relation: Relation::Success,
                ..
            }
        ) && op.path == "_#0.0"
            && get("_") == Some(SuccessInput)
        {
            return Exact;
        }
        if op.path.contains('?') {
            return Unknown;
        }
        if matches!(self.flow, StoredInto { reborrow: true, .. }) && op.mode == "shared" {
            return Other;
        }
        // Formatting may pack a shared borrow into a tuple, then reborrow
        // through that particular field. The sibling fields are unrelated.
        if matches!(self.flow, PassedByRef { mutable:false,.. }) && op.mode=="shared"
            && op.path.strip_suffix('*').is_some_and(|p| get(p)==Some(Borrow)) {
            return Borrow;
        }
        let v = get(&op.path).unwrap_or_else(|| match get("_") {
            Some(Borrow) if op.path.starts_with("_*") => Borrow,
            Some(Exact) if op.path.starts_with("_*") && matches!(op.mode.as_str(), "mut" | "shared") => Borrow,
            Some(v @ (Unknown | Independent | ResultItem)) => v,
            _ => Other,
        });
        if matches!(op.mode.as_str(), "mut" | "shared") && v == Exact {
            Borrow
        } else {
            v
        }
    }

    pub fn update(&self, state: &mut Origins, at: Loc, s: &Step) {
        if let Called { callee } = self.flow {
            state.called |= state.observed && at == callee && s.operation.starts_with("call:");
            return;
        }
        let Some((dst, path, _)) = &s.dest else {
            for d in &s.defs {
                state.values.retain(|(l, _), _| l != d);
            }
            return;
        };
        // A new definition is a new source occurrence, including
        // reinitialisation of a loop local. A move consumed by another
        // call is not an operand of a later, unrelated assignment.
        if matches!(self.flow, Replaced { .. }) {
            if path == "_" && *dst == self.root {
                state.observed = state.values.values().any(|v| *v == Exact)
            }
        } else if !matches!(self.flow, Returned { .. })
            && (*dst == self.root && path == "_"
                || s.operation.starts_with("call:") && s.inputs.iter().any(|op| self.read(state, op) == Exact))
        {
            state.observed = false;
        }
        let mut installed = vec![];
        if matches!(self.flow, WrittenThrough { .. }) && s.result_iter {
            installed.push((path.clone(), ResultItem));
        }
        if let Derived {
            producer,
            relation: Relation::Success,
            ..
        } = self.flow
        {
            // ControlFlow::Continue. The output of a custom Try need
            // not be a component of the input.
            if s.operation.ends_with("::Try::branch")
                && (producer.is_none() || s.inputs.iter().any(|i| self.read(state, i) == TryOperand))
            {
                installed.push((path.clone(), SuccessInput));
            }
        }
        if let Returned {
            producer: Some(call), ..
        }
        | Derived {
            producer: Some(call), ..
        } = self.flow
        {
            if at == call && s.operation.starts_with("call:") {
                state.observed = true;
                // Only a Continue projection after Try::branch can
                // turn the original call result into its success value.
                let link = if matches!(
                    self.flow,
                    Derived {
                        relation: Relation::Success,
                        ..
                    }
                ) {
                    TryOperand
                } else {
                    Exact
                };
                installed.push((path.clone(), link));
            }
        }
        let aggregate =
            matches!(s.operation.as_str(), "aggregate" | "array" | "closure") || s.operation.starts_with("variant#");
        for op in &s.inputs {
            let v = self.read(state, op);
            if matches!(
                self.flow,
                Derived {
                    producer: None,
                    relation: Relation::Success,
                    ..
                }
            ) && op.path == "_#0.0"
                && *dst != self.root
            {
                continue;
            }
            if matches!(
                self.flow,
                Derived {
                    producer: None,
                    relation: Relation::Wrapped,
                    ..
                }
            ) && op.local == self.root
                && op.mode == "move"
                && op.path.starts_with("_.")
            {
                installed.push((path.clone(), Exact));
            }
            if op.local == self.root
                && !matches!(self.flow, Replaced { .. })
                && !s.operation.starts_with("call:")
                && (op.path == self.source || matches!(self.flow, Returned { .. }))
                && !matches!(self.flow, Returned { producer: Some(_), .. })
                && (matches!(self.flow, Returned { .. }) || op.mode == if self.copying { "copy" } else { "move" })
            {
                state.observed = true;
            }
            let to = if aggregate {
                format!(
                    "{}{}.{}",
                    path,
                    s.operation.strip_prefix("variant").unwrap_or(""),
                    op.index
                )
            } else {
                path.clone()
            };
            if s.operation == "use" || aggregate {
                for ((l, p), val) in &state.values {
                    if *l != op.local || p.len() >= 48 {
                        continue;
                    }
                    if let Some(suffix) = p.strip_prefix(&op.path).filter(|s| s.starts_with(['.', '#'])) {
                        installed.push((format!("{to}{suffix}"), *val));
                    }
                }
                if v != Other {
                    installed.push((to, v))
                }
            } else if v != Other && (s.operation == "ref" || s.operation == "cast") {
                installed.push((to, if s.operation == "cast" { Unknown } else { v }));
            } else if s.operation.starts_with("call:")
                && !matches!(self.flow, Returned { .. } | Derived { .. })
                && v != Other
            {
                installed.push((
                    to,
                    match v {
                        Independent | ResultItem => v,
                        Borrow if self.guard && s.operation.ends_with("::DerefMut::deref_mut") => Borrow,
                        _ if s.ignores_input => Independent,
                        _ if s.result_iter => ResultItem,
                        _ => Unknown,
                    },
                ));
            }
        }
        state.values.retain(|(l, p), _| l != dst || !(path == "_" || path == p));
        for (p, v) in installed {
            state.values.insert((*dst, p), v);
        }
    }

    pub fn check(&self, m: &Mir, at: Loc, st: &Origins) -> Result<bool, &'static str> {
        let s = &m.steps[&at];
        let call = s.operation.starts_with("call:");
        let inputs = |arg: Option<usize>, mutable: Option<bool>| {
            let mut opaque = false;
            for op in &s.inputs {
                if arg.is_some_and(|a| op.index != a) {
                    continue;
                }
                if let Some(mutable) = mutable {
                    if op.ty != if mutable { "mut" } else { "shared" } {
                        continue;
                    }
                }
                if mutable.is_none()
                    && call
                    && st
                        .values
                        .iter()
                        .any(|((l, p), v)| *l == op.local && p != "_" && *v == Exact)
                {
                    opaque = true;
                }
                match self.read(st, op) {
                    Borrow if mutable.is_some() => return Ok(true),
                    Exact if mutable.is_none() => return Ok(true),
                    Unknown => opaque = true,
                    _ => (),
                }
            }
            if opaque {
                Err("opaque transfer")
            } else {
                Ok(false)
            }
        };
        let receipt = |to: u32| {
            let (dst, path, _) = s.dest.as_ref().ok_or("not a store")?;
            if *dst != to {
                return Err("different destination event");
            }
            let mut after = st.clone();
            self.update(&mut after, at, s);
            // A store back to the source resets observed. The right-hand
            // side must still carry the exact value read before that store.
            let restored = to == self.root && st.observed && matches!(self.flow, Moved { .. });
            if !after.observed && !restored && !self.alternate_store && !self.alternative {
                return Err("source not evaluated");
            }
            if s.operation == "other" {
                return Err("opaque store");
            }
            if self.temporary && path == "_" {
                // "into the temporary" can mean any of its fields.
                if after.values.iter().any(|((l, _), v)| *l == to && *v == Exact) {
                    return Ok(true);
                }
            }
            if self.target != "_" && path != "_" && self.target != *path {
                return Err("nested assignment");
            }
            if call && !matches!(self.flow, Returned { .. }) {
                return Err("call result as store");
            }
            if path != "_" && self.target == "_" {
                return Ok(false);
            }
            // A nested receipt does not prove equality with the parent.
            if self.target != "_"
                && after.values.iter().any(|((l, p), v)| {
                    *l == to && *v == Exact && p.strip_prefix(&self.target).is_some_and(|s| s.starts_with(['.', '#']))
                })
            {
                return Err("nested component");
            }
            if matches!(self.flow, StoredInto { reborrow: true, .. }) {
                return Ok(after.values.get(&(to, self.target.clone())) == Some(&Borrow));
            }
            match after.values.get(&(to, self.target.clone())) {
                Some(Exact) => Ok(true),
                Some(Unknown) => Err("opaque transfer"),
                Some(Borrow) if !matches!(self.flow, Returned { .. } | StoredInto { .. }) => {
                    Err("reborrow after a transfer")
                }
                _ => Ok(false),
            }
        };
        match self.flow {
            Derived { producer, to, relation } => {
                let (dst, path, ty) = s.dest.as_ref().ok_or("not an assignment")?;
                if *dst != to {
                    return Ok(false);
                }
                let mut after = st.clone();
                self.update(&mut after, at, s);
                let exact = |op: &Input| self.read(st, op) == Exact;
                Ok(match relation {
                    Relation::Reborrow(mutable) => {
                        path == "_"
                            && ty == if mutable { "mut" } else { "shared" }
                            && after.values.get(&(to, path.clone())) == Some(&Borrow)
                    }
                    Relation::Through => {
                        m.refs.contains(dst)
                            && m.steps.values().any(|def| {
                                def.operation.starts_with("call:")
                                    && def.dest.as_ref().is_some_and(|d| d.0 == *dst && d.1 == "_")
                            })
                            && path.starts_with("_*")
                            && s.operation == "use"
                            && s.inputs.iter().any(|op| exact(op) && op.mode == "move")
                    }
                    Relation::Wrapped => {
                        path == "_"
                            && s.operation.starts_with("variant#")
                            && (producer.is_none() || s.operation == "variant#1" && s.stmt.contains("::Some("))
                            && s.inputs.iter().any(exact)
                    }
                    Relation::Success => path == "_" && after.values.iter().any(|((l, _), v)| *l == to && *v == Exact),
                    Relation::ShortCircuit(value) => {
                        path == "_" && (producer == Some(at) && call || s.value == Some(value as u128))
                    }
                })
            }
            ClosureInit { local } => {
                Ok(local == self.root && s.operation == "closure" && s.dest.as_ref().is_some_and(|d| d.0 == local))
            }
            Replaced { call } if at == call => Ok(st.observed
                && s.inputs
                    .iter()
                    .any(|op| op.index == 0 && op.mode == "move" && self.read(st, op) == Exact)),
            PassedByRef { callee, mutable, arg } if at == callee && call => inputs(arg, Some(mutable)),
            Captured { by, mutable, call } if at == by && s.operation == "closure" => {
                if call.is_none() {
                    return inputs(None, Some(mutable));
                }
                let receiver = call.and_then(|loc| m.steps.get(&loc)).ok_or("unknown consumer")?;
                if !receiver.operation.starts_with("call:") {
                    return Err("unknown consumer");
                }
                if !receiver.inputs.iter().any(|op| op.ty == "closure") {
                    return Ok(false);
                }
                inputs(None, Some(mutable))
            }
            ReturnedRef { .. } => {
                if s.dest.as_ref().map(|d| d.0) != Some(0) || !s.inputs.iter().any(|i| i.local == self.holder) {
                    return Err("indirect return");
                }
                match st.values.get(&(self.holder, "_".into())) {
                    Some(Borrow) => Ok(true),
                    Some(Unknown) => Err("opaque lender"),
                    _ => Ok(false),
                }
            }
            IteratorInput { call } if call == at && s.into_iter.is_some() => {
                if self.conversion {
                    return inputs(Some(0), None);
                }
                if s.ignores_input && inputs(Some(0), None)? {
                    Ok(false)
                } else {
                    Err("unknown iterator contents")
                }
            }
            Moved { callee: Some(a), .. } | Copied { callee: Some(a), .. } if a == at && call => inputs(None, None),
            Moved {
                to: Some(l),
                callee: None,
                ..
            }
            | Copied {
                to: Some(l),
                callee: None,
                ..
            } => receipt(l),
            Moved {
                to: None, callee: None, ..
            }
            | Copied {
                to: None, callee: None, ..
            } => {
                if !s.inputs.iter().any(|o| o.local == self.root) || s.dest.as_ref().is_some_and(|d| d.0 == self.root) {
                    return Err("indirect read");
                }
                inputs(None, None)
            }
            StoredInto { ref place, .. } => receipt(place.local),
            Returned { producer, to } => {
                if producer.is_some_and(|x| !m.steps.get(&x).is_some_and(|s| s.operation.starts_with("call:"))) {
                    return Err("unresolved producer");
                }
                receipt(to)
            }
            WrittenThrough {
                place,
                through,
                indexed,
            } => {
                let (l, path, _) = s.dest.as_ref().ok_or("not a write")?;
                if path == "_" || through.is_some() && !path.contains('*') {
                    return Ok(false);
                }
                if indexed && through.is_none() {
                    return Err("index method");
                }
                if through.is_some_and(|v| v != *l) {
                    return Err("indirect writer");
                }
                if *l == place {
                    if self.result_payload {
                        return Ok(st.values.get(&(*l, "_".into())) == Some(&ResultItem));
                    }
                    if self.indexed_label {
                        return if st.values.get(&(*l, "_".into())) == Some(&ResultItem) {
                            Ok(false)
                        } else {
                            Err("unverified indexed lender")
                        };
                    }
                    return Ok(true);
                }
                let holder = path.split_once('*').map_or("_", |(prefix, _)| prefix);
                match st.values.get(&(*l, holder.into())) {
                    Some(Borrow) => Ok(true),
                    Some(Independent) => Ok(false),
                    Some(Unknown) if m.guards.contains(&place) => Ok(false),
                    Some(Unknown) => Err("opaque holder"),
                    _ if m.refs.contains(l) && m.refs.contains(&place) && *l > m.args => Ok(false),
                    _ => Err("unresolved holder"),
                }
            }
            Called { .. } => Ok(st.called),
            _ => Err("unresolved operand"),
        }
    }
}
