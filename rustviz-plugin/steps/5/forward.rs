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
