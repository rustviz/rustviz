#![allow(unused)]

fn before(p: Vec<u8>) -> Vec<u8> {
    p
}

fn choose(b: bool) -> u8 {
    if b { 1 } else { 2 }
}

fn another(b: bool) {
    if b {}
}

fn inspect(p: Option<u8>) {
    match p { Some(n) => (), None => () }
}

fn replace(mut p: Vec<u8>) {
    p = { vec![] };
}

fn update(mut n: u8) {
    n += { 1 };
}

fn pattern(pair: (bool, bool)) {
    let (b, c) = pair;
    if b {}
}

fn array() {
    let [b, c] = [true, false];
    if b {}
}

fn repeat(b: bool) {
    while b {}
}

fn after(mut p: Vec<u8>) {
    p = vec![];
}
