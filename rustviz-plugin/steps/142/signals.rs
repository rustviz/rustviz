#![allow(unused)]
fn read(i: i32) {}
fn show(c: char) {}
fn letter(c: &char) {}
fn write(c: &mut char) {}
fn post(x: String) {}
fn choose() -> i32 { 1 }

fn order(n: i32) -> bool {
    match n {
        -2 | 6 | -1 => true,
        _ => false,
    }
}

fn leading(n: i32) {
    match n {
        | 1 | 2 => read(2),
        _ => (),
    }
}

fn parens(n: &i32) {
    match n {
        &(2 | 3) => read(0),
        _ => (),
    }
}

fn letters(mut c: char) {
    if let k @ ('x' | 'X') = c {
        show(k);
    }
    c = '?';
}

fn ref_mut(mut c: char) {
    if let ref mut k @ ('a' | 'c' | 'e') = c {
        write(k);
    }
    c = '?';
}

fn explicit(c: char) {
    match &c {
        &('x' | 'z') => show(c),
        _ => (),
    }
}

fn middle(mut c: char) {
    let p = &c;
    match *p {
        'a' | 'e' => c = 'A',
        'i' | 'u' => letter(p),
        _ => c=' ',
    }
}

fn before(mut c: char, b: bool) {
    let p = &c;
    if b {
        match *p {
            'a' | 'e' => c = 'A',
            _ => (),
        }
    } else {
        c = ' ';
    }
}

fn pointer(mut x: i32) {
    let r = &mut x;
    if let 2 | 3 = *r { *r = 1; }
    x = 0;
}

fn literal(s: String) {
    match 2 {
        1 | 2 => post(s),
        _ => (),
    }
}

fn from_call() {
    if let answer @ (2 | 3) = choose() {
        read(answer);
    }
}

fn answer(n: u8) -> i32 {
    match n {
        0 | 255 => choose(),
        _ => 0,
    }
}

fn overlapping(k: u8) {
    match k {
        1..=5 | 4..10 => read(1),
        12 | 23 => read(2),
        _ => (),
    }
}

fn alternatives(x: u8) {
    match x {
        1 => read(1),
        2..=5 | 6 | 7 => read(2),
        8 | 9 => read(3),
        _ => (),
    }
}

fn first_table(x: u8) {
    match x {
        1 | 10..=15 | 3 => read(1),
        16..18 | 2 => read(2),
        _ => (),
    }
}

fn digit(c: char) -> bool {
    if let '0'..='9' | '_' = c { true } else { false }
}

fn x_of(n: i32) {
    if let x @ (..4 | 7..9 | 12) = n {
        read(x);
    }
}

fn two_bounds(mut c: char) {
    let p = &c;
    match *p {
        '0'..='9' | 'a'..='f' => c = '?',
        'A'..='F' => letter(p),
        _ => (),
    }
}

fn unicode(c: char) {
    match c {
        'ç' | 'ö' | 'é' => show(c),
        'Ý' | 'À' => (),
        _ => (),
    }
}

fn together(n: i32) {
    match n {
        1 | 2 => (),
        ..0 | 5.. => (),
        0 | 3 | 4 => (),
    }
}
