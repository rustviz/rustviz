#![allow(unused)]

fn divide(d: i32) {
    let pair = (1, {
        1 / d
    });
}

fn saved(mut x: i32) -> (i32, bool) {
    (x + 1, {
        x = 5;
        x == 2
    })
}

fn other(x: i32, unit: ()) -> i32 { x }

fn changed(mut x: i32) {
    let p = (other(x + 1, x = 5),);
}

fn units(mut n: i32) {
    let p = ((), n = 1, {
        n = 2;
    });
    let q = Some(n);
}

fn calculate(x: i32) {
    let p = (x + 1, true);
    let q = (p, false);
}
