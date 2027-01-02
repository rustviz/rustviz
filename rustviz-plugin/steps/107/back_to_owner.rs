#![allow(unused)]

fn say(s: &str) { println!("{s}"); }

fn call_if_immut(c: bool, a: String, b: String) {
    say(if c { &a } else { &b });
    println!("{a} {b}");
}

fn vec_copy(v: Vec<i32>, i: usize) {
    let x = v[i];
    println!("{x} {v:?}");
}

fn at_once(a: String) {
    say(&a);
}
