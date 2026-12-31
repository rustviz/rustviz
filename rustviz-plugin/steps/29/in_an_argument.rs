#![allow(unused)]
fn waiting(c: bool, a: String) {
    both(&a, if c { 1 } else { 2 });
}

fn choose(c: bool, a: String, b: String) {
    show(if c { &a } else { &b });
}

fn number(n: u8, a: String) {
    both(&a, match n { 0 => 1, _ => 2 });
}

fn first(c: bool, a: String) {
    let n = if c { 1 } else { 2 };
    both(&a, n);
}

fn both(a: &String, n: u8) {}
fn show(a: &String) {}
