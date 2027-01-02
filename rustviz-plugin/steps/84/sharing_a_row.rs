#![allow(unused)]

fn seats(row: &[i32]) -> usize {
    row.len()
}

fn open(row: &[i32], number: i32) -> bool {
    !row.is_empty() && row.contains(&number)
}

fn in_the_first_row(row: &[i32], number: &i32) -> bool {
    row.contains(number)
}

fn two_rows(first: &[i32], second: &[i32]) -> bool {
    first.len() > second.len() || first == second
}

fn longer(first: &[i32], second: &[i32]) -> bool {
    first > second
}

fn show(row: &[i32]) {
    println!("{row:?}");
}

fn count(row: &[i32]) -> usize {
    seats(row)
}

fn use_twice(row: &[i32]) {
    let copy = row;
    show(copy);
    show(row);
}

fn choose<'a>(first: &'a [i32], next: &'a [i32], early: bool) -> &'a [i32] {
    if early { first } else { next }
}

fn first_or_next(first: &[i32], next: &[i32], early: bool) {
    let row = choose(first, next, early);
    show(row);
}

fn as_an_input(list: Vec<i32>) {
    show(&list);
}

fn with_a_name(row: &[i32], flag: bool) -> usize {
    let first = row;
    if flag { seats(first) } else { row.len() }
}

fn replace<'a>(mut left: &'a [i32], right: &'a [i32], early: bool) {
    if early {
        left = right;
    }
    show(left);
}

fn pick_a_row(first: &[i32], second: &[i32], night: bool) {
    let best = if night && !first.is_empty() {
        first
    } else {
        second
    };
    show(best);
}

fn labels(names: &[String]) -> bool {
    names.is_empty()
}

fn words(names: &[&str]) -> usize {
    names.len()
}

fn some_letters(text: &str, letters: &[char]) -> bool {
    text.contains(letters)
}

fn all_letters(letters: &[char]) {
    println!("{letters:?}");
}

fn reverse_order(row: &mut [i32]) {
    row.reverse();
    show(row);
}

fn sort_row(row: &mut [i32]) {
    row.sort();
    println!("{row:?}");
}
