#![allow(unused)]
fn take(s: String) {}

fn digit(n: i8, letter: char, x: String, y: String) {
    if let -1 = n {
        take(x)
    }
    if let 'A' = letter {
        take(y)
    }
}

fn same_line(c: bool, s: String) {
    if let false=c{take(s);}
}

fn literal(x: String, y: String) -> String {
    if let true = false { x } else { y }
}
