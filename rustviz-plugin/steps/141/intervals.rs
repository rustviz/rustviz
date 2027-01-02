#![allow(unused)]
fn see(x: &i32) {}
fn read(x: &String) {}
fn take(x: String) {}
fn count(i: i32) {}
fn choose(s: &i32, n: i32) -> i32 { n }

fn both(mut i: i32) {
    let p = &i;
    match *p {
        1..=3 => i = 8,
        _ => i = 10,
    }
    count(i);
}

fn using(mut i: i32) {
    let p = &mut i;
    match *p {
        -2..3 => *p = 0,
        _ => i = 10,
    }
    count(i);
}

fn other(mut i: i32) {
    let p = &i;
    match *p {
        2..9 => i = 0,
        _ => see(p),
    }
}

fn later(mut i: i32) {
    let p = &i;
    match *p {
        1..4 => i = 0,
        -2..1 => see(p),
        _ => i = 10,
    }
}

fn waiting(mut x: i32, mut name:String) {
    let p = &name;
    match x {
        0..8 => name = String::new(),
        7..99 => read(p),
        _ => take(name),
    }
}

fn complete(mut x: u8) {
    let p = &x;
    match *p {
        0..=79 => x = 0,
        80.. => x = 80,
    }
}

fn test_let(mut n:i32) {
    let p = &n;
    if let 0..=2 = *p {
        n = 1;
    }
    n = 2;
}
fn inner(mut n:i32) {
    let p = &n;
    let k = if let 3..=6 = *p { *p } else { n = 0; 0 };
    count(k);
}

fn early(mut n:i32) {
    let p = &n;
    if let 1.. = *p { n = 3; } else { n = 7; }
}
fn late(mut n:i32) {
    let p = &n;
    if let ..8 = *p { n = 3; } else { n = 7; }
}

fn both_dates(mut n:i32) {
    let p = &n;
    if let 1..5 = *p { count(n); }
    if let 3..9 = *p { count(n); }
    n = 3;
}

fn mixed(mut i:i32) {
    let p = &i;
    match *p {
        -1 => i = 0,
        1..4 => i = 1,
        0 => i = 1,
        4..9 => i = 2,
        _ => i = 10,
    }
}
fn value(mut i:i32) {
    let p = &i;
    match p {
        1..5 => i=7,
        _ => i=8,
    }
}

fn adjusted(mut i:i32) {
    match &mut i {
        x @ 1..=5 => *x = 1,
        _ => i=9,
    }
}
fn zero(mut i:i32) {
    match &i {
        &x @ 1..=5 => count(x),
        _ => i=8,
    }
    i=12;
}

fn product(mut v: (i32,String)) {
    match v.0 {
        1..=8 => take(v.1),
        _ => (),
    }
}

fn through(mut v:(i32,String)) {
    let fact = &v.0;
    match *fact {
        -1..2 => v.0 = 0,
        1..4 => see(fact),
        _ => take(v.1),
    }
}

fn word(mut k:i32, mut x:i32) -> i32 {
    let r = &mut k;
    let n = choose(&x, {
        let y = match *r {
            ..0 => 1,
            0..=9 => *r,
            _ => 0,
        };
        y
    });
    k = n;
    x = n;
    k
}
