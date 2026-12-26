// Two ways to move a field. Exactly one String remains in both cases.
enum Either {
    Pair { left: String, right: String },
}

fn distinct(v: Either, b: bool) {
    if b {
        let Either::Pair { left: x, .. } = v;
        drop(x);
    } else {
        let Either::Pair { right: y, .. } = v;
        drop(y);
    }
}

fn same(v: Either, b: bool) {
    if b {
        let Either::Pair { left: x, .. } = v;
        drop(x);
    } else {
        let Either::Pair { left: y, .. } = v;
        drop(y);
    }
}

fn optional(v: Either, b: bool) {
    if b {
        let Either::Pair { left: x, .. } = v;
        drop(x);
    } else {
        drop(v);
    }
}

struct Key;

fn keys(p: (Key, Key, String), b: bool) {
    if b {
        drop(p.0);
    } else {
        drop(p.1);
    }
    drop(&p.2);
}

fn fixed(p: (Key, Key, String)) {
    drop(p.0);
    drop(&p.2);
}

// Dataflow may initialize a payload even on entry with Empty.
enum Choice {
    Both(String, String),
    Empty,
}

fn different_variant(v: Choice, b: bool) {
    match v {
        Choice::Both(l, _) if b => drop(l),
        Choice::Both(_, r) => drop(r),
        Choice::Empty => {}
    }
}

fn named_parts(p: (String, String), b: bool) {
    if b {
        drop(p.0);
    } else {
        drop(p.1);
    }
    let n = 0;
}
