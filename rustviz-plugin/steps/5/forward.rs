#![allow(unused)]

fn keep(s: String, u: ()) -> String { s }

// The second argument installs a String before the inner result exists.
fn later(mut s: String) -> String {
    keep(keep(s, s = String::from("a")), ())
}

// Here the first result has to precede the second argument.
fn earlier(mut s: String) -> String {
    s = keep(String::from("a"), s = s); s
}

fn take(s: String) {}
fn with(s: String, n: i32) -> String { s }
fn num(n: i32) -> i32 { n }

// Even a call without a mark separates this read from the result.
fn delayed(s: String) {
    take(with(s, num(1)))
}
