#![allow(unused)]
fn seats(row: &[i32]) -> usize {
    row.len()
}
fn all(list: Vec<i32>) {
    let row = &list[..];
    println!("{row:?}");
}
fn front(list: Vec<i32>, n: usize) -> usize {
    let row = &list[..n];
    seats(row)
}
fn back(list: Vec<i32>, n: usize) -> usize {
    seats(&list[n..])
}
fn middle(list: Vec<i32>, start: usize, end: usize) -> usize {
    seats(&list[start..end])
}
fn window(row: &[i32], start: usize, end: usize) -> &[i32] {
    &row[start..end]
}
fn all_again(row: &[i32]) -> &[i32] {
    &row[..]
}
fn test(list: Vec<i32>, n: usize) -> bool {
    n < list.len() && !list[n..].is_empty()
}
fn last_rows(list: Vec<i32>, n: usize) -> usize {
    list[n..].len()
}
fn print(list: Vec<i32>) {
    println!("{:?}", &list[1..]);
}
fn read_again(row: &[i32], n: usize) -> usize {
    row[n..].len()
}
fn last_names(names: Vec<String>) {
    let words = &names[1..];
    println!("{words:?}");
}
fn words(names: Vec<&str>) -> usize {
    names[..].len()
}
fn titles(a: String, b: String) {
    let books = vec![&a, &b];
    let titles = &books[..];
    println!("{titles:?}");
}
fn second_title(a: String, b: String) {
    let books = vec![&a, &b];
    let titles = &books[1..2];
    println!("{titles:?}");
}
fn first_book(a: String, b: String) {
    let books = vec![&a, &b];
    let titles = &books[..1];
    println!("{titles:?}");
}
fn choose_a_row(ready: bool, mut a: Vec<i32>, mut b: Vec<i32>) {
    let row = if ready { &a[..] } else { &b[1..] };
    println!("{row:?}");
    a.clear();
    b.clear();
}
fn one_row(rows: &[i32], early: bool) {
    let row = if early { &rows[..1] } else { &rows[1..] };
    println!("{row:?}");
}
fn empty_rows(row: &[i32]) -> bool {
    row[..0].is_empty()
}
