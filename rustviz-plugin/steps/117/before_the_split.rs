#![allow(unused)]

fn flag(mut a: bool, mut b: bool) {
    let mut p = &mut a;
    if a {
        p = &mut b;
    }
}

fn option(mut a: Option<String>, mut b: Option<String>) {
    let mut p = &mut a;
    *p = None;
    if let None = a {
        p = &mut b;
        *p = None;
    }
}

enum Coin {
    Penny,
    Dime,
}

fn coin(mut a: Coin, mut b: Coin) {
    let mut p = &mut a;
    match a {
        Coin::Penny => p = &mut b,
        Coin::Dime => p = &mut a,
    }
}

fn sometimes(mut a: bool, mut b: bool, c: bool) {
    let mut p = if c { &mut a } else { &mut b };
    if a {
        p = &mut b;
    }
}

fn together(a: bool, mut b: bool, mut c: bool) {
    let mut p = &mut b;
    if a {
        p = &mut c;
    }
}
