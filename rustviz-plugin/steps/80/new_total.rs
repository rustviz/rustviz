#![allow(unused)]

fn start_again(mut total: i32, reset: bool) -> i32 {
    total += if reset {
        total = 0;
        1
    } else {
        2
    };
    total
}

fn discount(mut total: i32, level: i32) -> i32 {
    total -= (
        match level {
            1 => 3,
            _ => 1,
        }
    );
    total
}
