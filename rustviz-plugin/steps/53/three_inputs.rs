#![allow(unused)]

fn pick<'a>(n: i32, x: &'a str, y: &'a str, z: &'a str) -> &'a str {
    match n {
        1 => x,
        2 => y,
        _ => z,
    }
}

fn middle<'a>(left: bool, right: bool, a: &'a i32, b: &'a i32) -> &'a i32 {
    if left {
        a
    } else if right {
        b
    } else {
        a
    }
}
