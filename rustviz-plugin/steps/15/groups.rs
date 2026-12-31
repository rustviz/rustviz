#![allow(unused)]

fn relay(a: String) -> String { a }
fn take(a: String, b: String) {}
fn see(a: &String, b: ()) {}

fn independent(x: String) {
    let old = String::from("a"); // rustviz: skip
    let both = Some(old); // rustviz: skip
    let y = x;
}

fn joint(x: String) {
    let t = String::from("t"); // rustviz: skip
    take(x, relay(t));
}

fn forward() {
    let t = relay(String::from("a")); // rustviz: skip
}

fn chain(s: String) {
    let a = s; // rustviz: skip
    let b = a; // rustviz: skip
}

fn order(x: String) {
    let mut t = String::from("a"); // rustviz: skip
    see(&x, t = String::from("b"));
}

fn names() {
    let x = 1; // rustviz: skip
    let x = 2;
}

fn captured(s: String) {
    let r = &s; // rustviz: skip
    let q = r; // rustviz: skip
    println!("{q}");
}

fn together() {
    let t = String::from("a"); // rustviz: skip
    let r = &t; // rustviz: skip
    let q = r; // rustviz: skip
    println!("{q}");
}

fn pair(x: i32) -> (i32, i32) {
    let t = 2; // rustviz: skip
    (x, t)
}

fn disjoint() {
    let n = 3; let m = n; // rustviz: skip
    let k = 0;
}

fn preserved() {
    let p = String::from("a"); // rustviz: skip
    p;
}

fn arithmetic() -> i32 {
    let n = 3; // rustviz: skip
    1 + n
}

fn diamonds(s: String) -> Option<String> {
    let mut trash = Some(String::from("a")); // rustviz: skip
    trash = Some(String::from("b"));
    Some(s)
}

fn alone() {
    let a = 3; // rustviz: skip
    (a, 9);
}

fn free() {
    let t = String::from("a"); // rustviz: skip
    let x = 4;
    let w = x; let i = 5; // rustviz: skip
}
