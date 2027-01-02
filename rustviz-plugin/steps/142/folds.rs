#![allow(unused)]
fn send(s:String) {}
fn read(i: &i32) {}
fn pass(n: i32) {}

fn keys(n: i32, s: String) {
    match n {
        0..=4 => (),
        5 | 7 | _ => send(s),
    }
}

fn upper(n: i32, s: String) {
    match n {
        1 => (),
        2..5 | _ => send(s),
    }
}

fn lower(n: i32, s: String) {
    match n {
        1 => (),
        2.. | _ => send(s),
    }
}

fn several(n: i32, s: String) {
    match n {
        1 => (),
        2..5 | 8 | _ => send(s),
    }
}

fn suffix(n: i32, s: String) {
    match n {
        0..2 => (),
        2..5 | 8 | _ => send(s),
    }
}

fn ending(mut n: i32, s:String) {
    let p = &n;
    match *p {
        0..=2 => read(p),
        ..0 | 4.. | _ => n = 3,
    }
    send(s);
}

fn joined(n: i32, s:String, b:bool) {
    match n {
        0 => (),
        k @ (2..5 | _ ) => {
            if b { send(s); }
            pass(k);
        }
    }
}

fn later(n: i32, s:String) {
    match n {
        0..=8 => (),
        9 | _ => (),
    }
    match n {
        0 => send(s),
        9.. | _ => (),
    }
}
