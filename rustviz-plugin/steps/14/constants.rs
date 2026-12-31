#![allow(unused)]

struct Point {
    x: i32,
    y: i32,
}

fn point() {
    let p = Point { x: 1, y: 2 };
}

fn units() {
    let pair = ((), ());
}

fn one_copy(n: i32) {
    let pair = (n, -1);
    let other = (false, n);
    let pair = ((n), (('é')), ((())), -0.0);
}

fn nested(n: i32) -> Option<((), i32)> {
    Some(((), n))
}

enum Reply { Yes, No }
use Reply::No as Answer;

fn alias() -> Reply {
    Answer
}
