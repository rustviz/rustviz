#![allow(unused, redundant_semicolons)]

fn together(b: bool) {
    let z;
    if true {
        match b { true => z = 1, _ => () }
    }
}

fn separate(b: bool) {
    let z;
    if true {
        match b { true => z = 1, _ => () };
    }
}

fn another(c: bool) {
    let x = 0;
    ;
    if c { let y = x; }
}

fn first(b: bool, s: String) {
    if b { let x = s; }
}

fn first_again(b: bool, mut s: String, fresh: String) {
    if b { let x = s; }
    s = fresh;
}
