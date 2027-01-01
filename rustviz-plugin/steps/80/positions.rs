#![allow(unused)]

fn report(ok: bool) {}

fn explain(first: bool, second: bool) {}

fn saved(a: bool, b: bool) {
    let ready = a && b;
    report(ready);
}

fn assigned(mut done: bool, a: bool, b: bool) {
    done = a || b;
}

fn through(done: &mut bool, a: bool, b: bool) {
    *done = a && b;
}

fn arguments(a: bool, b: bool, c: bool) {
    explain(a && b, b || !c);
}

fn answers(a: bool, b: bool, c: bool) -> bool {
    if a {
        b && c
    } else {
        b || !c
    }
}

fn matches(a: bool, b: bool, c: bool) -> bool {
    match a && b {
        true => b || c,
        false => !a && c,
    }
}

fn pair(a: bool, b: bool, c: bool) {
    let votes = (a && !b, b || c);
}

fn same_vote(a: bool, b: bool, c: bool) -> bool {
    (a && b) == (b || c)
}

fn skip_value(a: bool) -> bool {
    a && false
}

fn returned(a: bool, b: bool) -> bool {
    return a || true;
}
