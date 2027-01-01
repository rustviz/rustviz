#![allow(unused)]

fn both(a: bool, b: bool) {
    if a && b {}
}

fn either(a: bool, b: bool) {
    if a || b {}
}

fn all(a: bool, b: bool, c: bool) -> bool {
    a && b && c
}

fn last(a: bool, b: bool, c: bool) -> bool {
    a && (b || !c)
}

fn turned(a: bool, b: bool, c: bool) {
    if !(a && (b || !c)) {}
}

fn saved_first(a: bool, b: bool, c: bool) -> bool {
    ({ a && b }) && c
}

fn read_twice(a: bool, b: bool) {
    let ok = a && b;
    if ok {}
}

fn decide(a: bool, b: bool, c: bool) -> bool {
    if a && b {
        c
    } else if b || c {
        !a
    } else {
        a || b
    }
}
