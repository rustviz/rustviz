#![allow(unused)]

fn count(s: String) -> usize {
    s.len()
}

fn duplicate(s: String) -> String {
    s.clone()
}

fn take(s: String) {}

fn replace(mut s: String) {
    let size = s.len();
    s = s.clone();
    take(s.clone());
    take(s);
}

fn compare(x: String, y: String) -> bool {
    x.len() <
        y.len()
}

fn reference(s: &String) -> usize { s.len() }
fn number(n: i32) -> i32 { n.clone() }
