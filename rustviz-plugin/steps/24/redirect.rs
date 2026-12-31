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
