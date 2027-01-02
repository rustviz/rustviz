#![allow(unused)]

fn first_title(mut red: String, mut blue: String) {
    let mut books = vec![&red, &blue];
    let title = books.pop().unwrap();
    books.clear();
    println!("{title}");
    red.clear();
    blue.clear();
}

fn from_an_option(mut book: String) {
    let entry = Some(&book);
    let title = entry.unwrap();
    println!("{title}");
    book.clear();
}

fn earlier(mut book: String) {
    let entry = Some(book.as_str());
    let title = entry.unwrap();
    book.push('!');
}

fn by_value(mut book: String) {
    let entry = Some(&book);
    let title = entry.unwrap();
    let old = entry;
    println!("{title}");
    book.clear();
}

fn a_different_name(book: String) {
    let entry = Some(&book);
    let title = entry.unwrap();
    let first = title;
    println!("{first}");
}

fn already_chosen(mut red: String, mut blue: String) {
    let mut entry = Some(&red);
    entry = Some(&blue);
    let title = entry.unwrap();
    red.clear();
    println!("{title}");
    blue.clear();
}

fn earlier_title(mut red: String, mut blue: String) {
    let mut entry = Some(&red);
    let title = entry.unwrap();
    entry = Some(&blue);
    println!("{title}");
    red.clear();
    blue.clear();
}

fn two_names(mut red: String, mut blue: String, flag: bool) {
    let first = Some(&red);
    let second = Some(&blue);
    let entry = if flag { first } else { second };
    let title = entry.unwrap();
    println!("{title}");
    red.clear();
    blue.clear();
}

fn selecting(mut red: String, mut blue: String, flag: bool) {
    let entry = if flag { Some(&red) } else { Some(&blue) };
    let title = entry.unwrap();
    println!("{title}");
    red.clear();
    blue.clear();
}

fn change(mut red: String, mut blue: String, flag: bool) {
    let mut entry = Some(&red);
    if flag {
        entry = Some(&blue);
    }
    let title = entry.unwrap();
    println!("{title}");
    red.clear();
    blue.clear();
}

fn choosing_a_title(mut red: String, mut blue: String, flag: bool) {
    let left = Some(&red);
    let right = Some(&blue);
    let title = if flag { left.unwrap() } else { right.unwrap() };
    println!("{title}");
    red.clear();
    blue.clear();
}

fn one_or_the_other(mut red: String, mut blue: String) {
    let entry = Some(&red);
    let title = entry.unwrap_or(&blue);
    println!("{title}");
    red.clear();
    blue.clear();
}

fn usually_red(mut red: String, mut blue: String) {
    let entry = Some(red.as_str());
    let title = entry.unwrap_or(&blue);
    println!("{title}");
    red.clear();
    blue.clear();
}

fn after_a_pop(mut red: String, mut blue: String, mut other: String) {
    let mut books = vec![&red, &blue];
    let title = books.pop().unwrap_or(&other);
    drop(books);
    println!("{title}");
    red.clear();
    blue.clear();
    other.clear();
}

fn to_a_list(mut first: String, mut second: String) {
    let entry = Some(&first);
    let title = entry.unwrap();
    let mut books = vec![title, &second];
    let last = books.pop().unwrap();
    drop(books);
    println!("{last}");
    first.clear();
    second.clear();
}

fn part_of_a_title(mut book: String) {
    let title = Some(book.as_str()).unwrap().trim();
    println!("{title}");
    book.clear();
}

fn given_a_title(entry: Option<&String>) -> &String {
    entry.unwrap()
}

fn with_a_name(entry: Option<&str>) -> &str {
    let title = entry.unwrap();
    title
}

fn given_a_book(entry: Option<&str>) -> usize {
    entry.unwrap().len()
}

fn permitted(entry: Option<&str>, ready: bool) -> bool {
    ready && !entry.unwrap().is_empty()
}

fn two_copies(x: &String, y: &String) -> bool {
    let chosen = std::cmp::max(x, y);
    !chosen.is_empty()
}

fn undisturbed(mut x: String, mut y: String) {
    let chosen = std::cmp::max(&x, &y);
    println!("{chosen}");
    x.clear();
    y.clear();
}

fn identity(mut x: String) {
    let title = std::convert::identity(&x);
    println!("{title}");
    x.clear();
}

fn show(s: &String, n: usize) {
    println!("{s} {n}");
}

fn earlier_argument(a: String, b: String) {
    let mut books = vec![&a, &b];
    show(books.pop().unwrap(), {
        books.clear();
        2
    });
}

fn printed(a: String, b: String) {
    let mut books = vec![&a, &b];
    println!("{}", books.pop().unwrap());
    books.clear();
}

fn the_last_value(mut a: String) {
    let entry = Some(&a);
    let title = entry.expect("an earlier book");
    println!("{title}");
    a.clear();
}

fn chosen_at_the_call(mut a: String, mut b: String, mut d: String, flag: bool) {
    let entry = Some(&a);
    let title = entry.unwrap_or(if flag { &b } else { &d });
    println!("{title}");
    a.clear();
    b.clear();
    d.clear();
}

fn main() {
    let a = String::from("Birds");
    let b = String::from("Trees");
    let mut books = vec![&a, &b];
    let title = books.pop().unwrap();
    books.clear();
    println!("{title}");
}
