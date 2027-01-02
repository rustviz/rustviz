#![allow(unused)]

struct Pair {
    left: String,
    right: String,
}

fn take(s: String) {}
fn show(s: &String) {}

fn choose(first: bool, row: Pair) {
    if first {
        take(row.left);
    } else {
        take(row.right);
    }
}

fn replace(clear: bool, mut row: Pair) {
    take(row.left);
    if clear {
        row.left = String::new();
    }
    take(row.right);
}

fn lend(first: bool, row: Pair) {
    let name = if first { &row.left } else { &row.right };
    let book = &row;
    show(&book.left);
    show(name);
}

fn update(first: bool, row: &mut Pair, new: String) {
    row.left = if first { new } else { String::new() };
    show(&row.right);
}

fn clear(first: bool, mut row: Pair) {
    let p = &mut row;
    let name = &mut p.left;
    if first {
        name.clear();
    } else {
        p.right.clear();
    }
    row.left.clear();
}
