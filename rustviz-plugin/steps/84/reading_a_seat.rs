#![allow(unused)]

fn seat_price(row: &[i32], i: usize) -> i32 {
    match row[i] {
        0 => 2,
        _ => 1,
    }
}

fn available(row: &[bool], i: usize) -> bool {
    if let true = row[i] { false } else { true }
}

fn last_read(row: &mut [i32], i: usize) -> i32 {
    let before = &mut *row;
    let price = row[i];
    price
}

fn twice(row: &mut [i32], i: usize) -> i32 {
    let before = &mut *row;
    let first = row[i];
    let second = row[i];
    first + second
}

fn after_a_check(row: &mut [i32], i: usize) -> bool {
    let before = &mut *row;
    if let 1 = row[i] {
        true
    } else {
        false
    }
}

fn on_two_lines(row: &mut [i32], i: usize) -> i32 {
    let before = &mut *row;
    match row[
        i
    ] {
        0 => 1,
        _ => 2,
    }
}

fn two_numbers(row: &mut [i32], mut i: usize) -> i32 {
    let address = &mut i;
    let before = &mut *row;
    if let 1 = row[i] { 20 } else { 0 }
}

fn only_when_open(row: &mut [bool], i: usize, open: bool) -> bool {
    let before = &mut *row;
    let booked = open && row[i];
    booked
}

fn either_name(row: &mut [i32], i: usize, early: bool) -> i32 {
    let before = &mut *row;
    if early { before[i] } else { row[i] }
}

fn repeated(row: &mut [i32], i: usize, open: bool) -> bool {
    let before = &mut *row;
    let high = open && row[i] > 10 || row[i] < 0;
    high
}

fn in_the_middle(row: &mut [i32]) -> i32 {
    let before = &mut *row;
    let middle = row[row.len() / 2];
    middle
}

fn in_the_key(row: &mut [i32], mut i: usize) -> i32 {
    let before = &mut *row;
    let position = &mut i;
    let price = row[{
        let seat = i;
        seat
    }];
    price
}

fn two_seats(row: &mut [i32], mut i: usize) -> bool {
    let position = &mut i;
    let before = &mut *row;
    { let seats = vec![row[
        i
    ], row[
        i
    ]]; seats.is_empty() }
}
