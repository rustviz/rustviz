#![allow(unused)]

enum Turn {
    Left,
    Ahead,
    Right,
}

fn turn(d: Turn, x: String, y: String) -> String {
    let z = if let Turn::Left = d {
        x
    } else {
        y
    };
    let after = d;
    z
}

fn exchange(d: Turn, a: Turn, b: Turn) -> Turn {
    if let Turn::Right = d { a } else { b }
}
