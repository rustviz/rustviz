#![allow(unused)]

fn show(n: usize) {}

fn pair(n: usize, m: usize) {}

fn first(text: &str, c: bool) {
    show(if c { text.len() } else { 0 });
}

fn second(word: &str, n: usize) {
    pair(n, match n {
        0 => 1,
        _ => word.len(),
    });
}

fn push(piece: &str, c: bool, mut v: Vec<usize>) {
    v.push(if c {
        piece
            .len()
    } else {
        0
    });
}
