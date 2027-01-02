#![allow(unused)]
enum Mark { A, B, C, D }
enum Page { Title(String), Heading(String), Blank, Note(String), Quote(String) }
fn take(s: String) {}
fn count(x: i32) {}
fn read(s: &String) {}
fn digit(x: u8) {}
fn read_number(s: &String) -> i32 {0}

fn first(c: i32) -> i32 {
    match c {
        1 | 2 => 3,
        _ => 4,
    }
}

fn entire(c: bool) -> i32 {
    match c {
        true | false => 3,
    }
}

fn ends(c: i32) -> i32 {
    match c {
        2 => 2,
        0 | -1 | 1 => 3,
        7 => 7,
        _ => 4,
    }
}

fn both(c: i32) -> i32 {
    match c {
        0 | 1 => 3,
        -3 | -2 => 7,
        _ => 4,
    }
}

fn implicit(c: i32) {
    if let 0 | 1 = c { count(c); }
}

fn literal(c: Mark) {
    match c {
        Mark::A | Mark::B => count(1),
        _ => count(4),
    }
}

fn two(c: Mark) {
    match c {
        Mark::A | Mark::C => count(1),
        Mark::B | Mark::D => count(4),
    }
}

fn direct(c: Page) {
    match c {
        Page::Title(_) | Page::Heading(_) => count(1),
        _ => count(4),
    }
}

fn many(c: i32) {
    match c {
        1..=5 | 10 | 14 => count(3),
        2..=8 => count(7),
        9 | 15..18 => count(10),
        _ => count(4),
    }
}

fn overlap(c: i32) {
    match c {
        0..=8 | 7..16 => count(1),
        17 | 18 | 19 => count(5),
        _ => count(4),
    }
}

fn binding(c: i32) {
    match c {
        z @ (1 | 3) => count(z),
        _ => count(4),
    }
}

fn separate(c: i32) {
    match c {
        z @ 1 | z @ 3 => count(z),
        _ => count(4),
    }
}

fn name(c: Page) {
    match c {
        Page::Title(t) | Page::Heading(t) => take(t),
        _ => (),
    }
}

fn title(mut c: Page) {
    match c {
        Page::Title(_) => (),
        Page::Note(x) | Page::Heading(x) => take(x),
        Page::Blank => (),
        Page::Quote(t) => take(t),
    }
    c = Page::Blank;
}

fn just(c: Result<String,String>) {
    match c {
        Ok(s) | Err(s) => take(s),
    }
}

fn move_it(c: Page) {
    if let Page::Title(t) | Page::Heading(t) = c { take(t); }
}

fn shadow(c: Page) {
    let t = String::new();
    if let Page::Title(t) | Page::Heading(t) = c { take(t); }
    take(t);
}

fn pointer(mut c: Page) {
    match &c {
        Page::Title(t) | Page::Heading(t) => read(t),
        _ => (),
    }
    c = Page::Blank;
}

fn explicit(mut c: Page) {
    match c {
        Page::Title(ref t) | Page::Heading(ref t) => read(t),
        _ => (),
    }
    c = Page::Blank;
}

fn keep(mut c: Page) {
    let t = match &c {
        Page::Title(t) | Page::Heading(t) => read_number(t),
        _ => 2,
    };
    c = Page::Blank;
}

fn named(c: i32) {
    if let x @ (1 | 5 | 7) = c { count(x); }
}

fn named_range(c: i32) {
    match c {
        z @ (1..=3 | 6..=7) => count(z),
        _ => (),
    }
}

fn named_bounds(c: i32) {
    match c {
        z @ 1..=3 | z @ 6..=7 => count(z),
        _ => (),
    }
}

fn same(c: i32) -> i32 {
    match c {
        1 | 1 => 3,
        _ => 4,
    }
}

fn rest(c: i32) -> i32 {
    match c {
        0 => 1,
        1 | _ => 3,
    }
}
