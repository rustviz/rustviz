#![allow(unused)]

fn signed(n: i8, d: i8) -> i8 {
    let a = -n;
    let b = (a + 1) *
        (n - d);
    b / d % n
}

fn unsigned(n: u128, d: u128) -> u128 {
    n / d + n % d
}

fn real(x: f64, y: f64) -> f64 {
    let a = 2.5 * -x;
    a / y % 1.0
}

fn literals() -> i32 {
    return (-5 + 1) /
        -2;
}
