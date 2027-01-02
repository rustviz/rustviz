#![allow(unused)]

fn available(row: &[i32]) -> bool {
    !row.is_empty() && row[0] > 0
}

fn booked(row: &[bool], i: usize) -> bool {
    i < row.len() && row[i]
}

fn sum(row: &[i32], i: usize) -> i32 {
    row[i] + row[i]
}

fn printed(row: &[i32], i: usize) {
    println!("{}", row[i] + 1);
}

fn first_two(row: &mut [i32]) -> Vec<i32> {
    vec![row[0], row[1]]
}

fn places(row: &[usize], i: usize) -> usize {
    row[row[i]]
}

fn middle(row: &[i32]) -> i32 {
    row[row.len() / 2]
}

fn last_two(row: &[i32]) -> i32 {
    let i = row.len() - 1;
    let mut total = row[i];
    total += row[i - 1];
    total
}

fn score(row: &[i32], i: usize) -> i32 {
    ((row)[(i)])
}

fn new_row<'a>(mut row: &'a [i32], next: &'a [i32]) -> i32 {
    row[{
        row = next;
        0
    }]
}

fn plus_one(n: i32) -> i32 {
    n + 1
}

fn later(mut scores: Vec<i32>, i: usize) -> i32 {
    let row = &scores[..];
    let n = row[
        i
    ];
    scores.clear();
    plus_one(n)
}

fn either(open: bool, a: Vec<i32>, b: Vec<i32>, i: usize) -> i32 {
    let row = if open { &a[..] } else { &b[1..] };
    plus_one(row[i])
}

fn cheaper(sale: bool, prices: Vec<i32>, i: usize) -> bool {
    let row = &prices[..];
    sale && row[
        i
    ] < 10
}

fn selected(sale: bool, prices: Vec<i32>, i: usize) -> i32 {
    let row = &prices[..];
    if sale { row[i] } else { 10 }
}

fn clear_after_reading(mut values: Vec<i32>, i: usize) -> i32 {
    let row = values.as_slice();
    let mut old = 0;
    old = row[i];
    values.clear();
    old
}

fn on_the_right(open: bool, mut values: Vec<i32>, i: usize) {
    let row = &values[..];
    if !open || row[i] < 5 {
        values.push(8);
    }
    values.clear();
}
