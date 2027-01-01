#![allow(unused)]

fn use_number(n: u8) {}
fn fresh() -> u8 { 1 }

fn first(c: bool) {
    if c {
        let side = fresh(); // rustviz: skip
        let page = 2;
        use_number(page);
    }
}

fn second() {
    let page = fresh(); // rustviz: skip
    match page {
        1 => (),
        _ => (),
    }
}

fn third(c: bool, mut n: u8) {
    let old = &n; // rustviz: skip
    if c {
        n = 1;
    }
}
