#![allow(unused)]

fn two(x: &i32, y: &i32) {}

fn choose(m: bool, a: i32, b: i32) {
    let p = &b;
    two(p, if m { &a } else { p });
}

fn three(x: &i32, y: &i32, n: i32) {}

fn wait(m: bool, mut a: i32, mut b: i32) {
    let p = &b;
    three(p, if m { &a } else { p }, {
        let n = 1;
        n
    });
    a += 1;
    b += 1;
}

fn only_later(m: bool, mut a: i32, mut b: i32) {
    let p = &b;
    three(&a, if m { &a } else { p }, {
        let n = 1;
        n
    });
    b += 1;
}

fn show(x: &str, y: &str) {}

fn through_result(i: i32, a: String, b: String) {
    let p = b.as_str();
    show(p, match i {
        1 => &a,
        _ => p.trim(),
    });
}
