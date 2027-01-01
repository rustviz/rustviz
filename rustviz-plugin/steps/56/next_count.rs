#![allow(unused)]

fn slot(number: &mut i32) -> &mut i32 {
    number
}

fn count(mut total: i32) {
    let current = slot(&mut total);
    let next = &mut *current;
    *next += 1;
    let seen = *current;
    let answer = total;
}
