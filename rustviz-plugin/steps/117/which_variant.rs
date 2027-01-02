#![allow(unused)]

fn show(n: i32) {}

fn unused() {
    let mut a = Some(String::from("x"));
    let p = &mut a;
    if let None = a {
        show(1);
    }
    let b = a;
}

enum Coin {
    Penny,
    Dime,
}

fn changed(mut a: Coin) {
    let p = &mut a;
    *p = Coin::Dime;
    match a {
        Coin::Penny => show(1),
        Coin::Dime => show(2),
    }
    let b = a;
}

fn again(mut a: Option<String>) {
    let p = &mut a;
    a = None;
    let q = &mut a;
    if let None = a {
        show(1);
    }
}
