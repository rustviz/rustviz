#![allow(unused)]
fn keep(s: String) -> String { s }

fn choose(c: bool, x: String, y: String) -> String {
    keep(if c { x } else { y })
}

fn refill(c: bool, mut s: String, t: String) {
    s = keep(if c { t } else { s });
}
