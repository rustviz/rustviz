#![allow(unused,unused_parens)]
enum Page { Blank, Draft, Note(String), Row { n:i32 } }
fn send(n: i32) {}
fn see(n:&i32) {}
fn look(c:&Page) {}

fn around(c: &Page) {
    match c {
        &(Page::Draft | Page::Blank) => look(c),
        _ => (),
    }
}

fn around_a_tag(c: &Page) {
    match c {
        &(Page::Draft) => look(c),
        _ => (),
    }
}

fn around_a_pair(c: &Page) {
    match c {
        &(Page::Note(_) | Page::Row { n: _ }) => look(c),
        _ => (),
    }
}

fn spread(c:&Page) {
    match c {
        &Page::Draft | &Page::Blank => look(c),
        _ => (),
    }
}

fn combine(c:&Page) {
    match c {
        Page::Blank | &Page::Draft => look(c),
        &Page::Note(_) | Page::Row { .. } => (),
    }
}

fn all(c:&Page) {
    match c {
        &Page::Note(_) => (),
        name @ (Page::Draft | Page::Blank | Page::Row { .. }) => look(name),
    }
}

fn mutable(c:&mut Page) {
    match c {
        &mut (Page::Draft | Page::Note(_)) => look(c),
        _ => (),
    }
}

fn prefix(i:i32) {
    match i {
        | 0 | -1 => send(i),
        | (2..4 | 7) => (),
        _ => (),
    }
}

fn pair(i:i32) {
    match i {
        (| 3 | 9) => send(i),
        _ => (),
    }
}

fn two(i:i32) {
    match i {
        (| 3 | 4) | (| 2 | 5) => send(i),
        _ => (),
    }
}

fn named(i:i32) {
    match i {
        k @ (| 3 | 5) => send(k),
        _ => (),
    }
}

fn outer(i:i32) {
    match i {
        a @ b @ (3 | 5) => { send(a); send(b); },
        _ => (),
    }
}

fn explicitly(i:&i32) {
    match i {
        &(1 | 3) => (),
        4..9 | &12 => (),
        _ => (),
    }
}

fn split(i:&i32) {
    match i {
        &1 | 2..4 | &6 => (),
        _ => (),
    }
}

fn spread2(i:&i32) {
    match i {
        1 | &2 | &3 => (),
        _ => (),
    }
}

fn fallback(i:&i32) {
    match i {
        &1 | &2 => (),
        &(3 | _) => (),
    }
}

fn always(i:&i32) {
    match i {
        &1 => (),
        &(2 | _) => (),
    }
}

fn bars(i:i32) {
    if let | 1 | 2 = i { send(i) }
}

fn value(i: i32) {
    match i {
        k @ ((1 | 2) | (| 3 | (4 | 5))) => send(k),
        _ => (),
    }
}

fn once(i: i32) {
    match i {
        (| 1) => send(i),
        _ => (),
    }
}
