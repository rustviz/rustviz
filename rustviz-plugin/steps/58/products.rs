#![allow(unused)]

struct Point { x: i32, y: i32 }
enum Direction { Left, Right }

fn divide(a: i32, b: i32) -> Option<i32> {
    if b == 0 { None } else { Some(a / b) }
}

fn direction(d: Direction) {}

fn example(left: bool) {
    let p = if left {
        Point { x: 1, y: 2 }
    } else {
        Point { x: 2, y: 1 }
    };
    direction(if left { Direction::Left } else { Direction::Right });
}

fn grid(c: bool, x: i32) {
    if c {
        let here = Point { x, y: x + 1 };
    }
    let pair = (x, x);
}

fn pair(c: bool) -> (i32, i32) {
    match c {
        true => (1, 2),
        false => (2, 1),
    }
}

fn number(c: bool, s: &String) -> Option<usize> {
    if c { Some(s.len() + 1) } else { None }
}

fn before_the_last_field(c: bool, a: String, b: String) {
    let pair = if c {
        (a, b)
    } else {
        (
            b,
            a
        )
    };
}
