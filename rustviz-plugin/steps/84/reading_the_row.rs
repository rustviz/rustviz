#![allow(unused)]

fn show(row: &[&String]) {
    println!("{row:?}");
}

fn copy(a: String, b: String) {
    let books = vec![&a, &b];
    let titles = &books[..];
    let more = titles;
    println!("{more:?}");
    println!("{books:?}");
}

fn show_them(a: String, b: String) {
    let books = vec![&a, &b];
    let titles = &books[1..];
    show(titles);
}

fn move_later(a: String, b: String) {
    let books = vec![&a, &b];
    show(&books[..]);
    let list = books.len();
    let first = a;
    let second = b;
    println!("{first} {second} {list}");
}

fn again(a: String, b: String) {
    let books = vec![&a, &b];
    let titles = &books[..];
    let more = &titles[1..];
    println!("{more:?}");
}

fn two_lists(a: String, b: String, one: bool) {
    let books = vec![&a];
    let others = vec![&b];
    let list = if one { &books[..1] } else { &others[..] };
    println!("{list:?}");
    let first = a;
    let second = b;
}

fn next(a: String, b: String) {
    let books = vec![&a];
    let other = vec![&b];
    let mut titles = &books[0..1];
    println!("{titles:?}");
    titles = &other[..];
    println!("{titles:?}");
}

fn last_read(a: String, b: String) {
    let books = vec![&a, &b];
    let titles = &books[..1];
    show(titles);
    let first = a;
    let second = b;
}
