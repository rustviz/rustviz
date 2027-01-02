#![allow(unused)]

fn id(n: i16) -> i16 { n }

fn later(mut x: i16, d: i16) -> i16 {
    x += id({
        x = 4;
        2
    });
    x -= d;
    x *= x;
    x /= d;
    x %= 5;
    x
}

fn pending(mut n: f32) -> () {
    let completed = n +=
        1.0;
    completed
}

fn outside(mut x: u32) {
    x += { x = 2; 5 };
}
