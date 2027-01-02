#![allow(unused)]

fn size(s: String) -> i32 { 7 }
fn choose(n: i32, b: bool) -> i32 { n }

fn through(s: String, x: i32) -> i32 {
    let y = size(s) +
        x;
    choose(y, x == y)
}

fn two(x: i32, mut y: i32) -> i32 {
    let z = x - {
        let old = y;
        y = old + 1;
        y
    };
    z + y
}

fn only(a: i32, b: i32) {
    a + b;
    a;
}

fn store(mut x: i32, d: i32, s: String, kept: String) -> i32 {
    x = d / {
        let b = s;
        x
    };
    x
}

fn earlier(mut x: i32) -> i32 {
    let y = x + {
        x = 5;
        x
    };
    y
}

fn sum(a: i32) { let y = a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a; }
