// Minimal compiler witnesses for predicates that normally agree with
// the layout. The one-target switch is valid in rustc's built MIR.
#![feature(core_intrinsics, custom_mir)]
#![allow(internal_features)]
use std::intrinsics::mir::*;

#[custom_mir(dialect = "built")]
fn no_choice(x: bool) {
    mir! {
        { match x { _ => only } }
        only = { Return() }
    }
}

fn reads(a: &String, b: &String, test: bool) -> usize {
    let x;
    if test {
        x = a;
    } else {
        x = b;
    }
    let mut y = b;
    let _n = a.len();
    let n = a.len();
    n + x.len() + y.len()
}

fn borrow(v: &mut Vec<usize>, other: &mut Vec<usize>, select: bool) {
    let mut p = v;
    p.push({ p = other; p.len() });
    let s = &p;
    if select { s.len(); }
}

fn guarded(x: Option<&String>) -> usize {
    match x {
        Some(s) if !s.is_empty() => s.len(),
        _ => 0,
    }
}
