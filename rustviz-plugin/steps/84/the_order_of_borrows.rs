#![allow(unused)]

fn grow(mut row: Vec<usize>) {
    row.push(row.len());
}

fn switch_ends(row: &mut [i32]) {
    row.swap(0, row.len() - 1);
}

fn switch_seats(mut row: Vec<i32>) {
    let end = row.len() - 1;
    row.swap(0, end);
}

fn fill_seats(mut row: Vec<i32>) {
    let first = row[0];
    row.fill(first);
}

fn show(n: &i32) {
    println!("{n}");
}

fn print_title(title: &String) {
    println!("{title}");
}

fn five() {
    show(&5);
}

fn a_sum() {
    show(&(1 + 2));
}

fn adding_one(x: i32) {
    show(&(x + 1));
}

fn an_empty_title() {
    print_title(&String::new());
}

fn bump(n: &mut i32) -> i32 {
    *n += 1;
    *n
}

fn total(mut n: i32) {
    n += bump(&mut n);
}

fn append(mut s: String, t: String) {
    s += &t;
}

fn same_title(mut s: String) {
    s += &s.clone();
}

fn main() {
    five();
    a_sum();
    adding_one(4);
    an_empty_title();
}
