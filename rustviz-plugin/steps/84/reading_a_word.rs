#![allow(unused)]

fn first<'a>(x: &'a String, y: &String) -> &'a String { x }

fn on_the_table(a: String, b: String) {
    let title = first(&a, &b).as_str();
    println!("{title}");
}

fn first_sentence(a: String, b: String) -> bool {
    first(&a, &b).contains("A")
}

fn try_both(books: Vec<String>, query: String) -> bool {
    books[0].contains(&query) && books[1].contains(&query)
}

fn starts(books: Vec<String>) -> bool {
    books[0].starts_with(books[1].as_str())
}

fn all_books(mut books: Vec<String>) -> bool {
    let text = books[0].as_str();
    let held = text.starts_with(&books[1]);
    books.clear();
    held
}

fn both(books: Vec<String>, query: &str) -> bool {
    books[0].contains(&query)
}

fn another(books: Vec<&String>) -> bool {
    books[0].contains(books[1])
}

fn through_a_slice(text: &String) -> bool {
    text[1..].contains("a")
}

fn by_line(text: &str, token: &char) -> bool {
    text[1..].starts_with(*token)
}

fn a_number(numbers: Vec<i32>) -> String {
    numbers[0].to_string()
}

fn lookup(numbers: Vec<Vec<i32>>, n: i32) -> bool {
    numbers[0].contains(&n)
}

fn from_a_list(names: Vec<Vec<String>>) -> bool {
    names[0].is_empty()
}

fn empty_string(mut names: Vec<String>) {
    names.push(names[0].trim().to_string());
}

fn same(books: Vec<String>, title: String) -> bool {
    books[0] == title
}

fn both_titles(books: Vec<String>) -> bool {
    books[0] == books[1]
}

fn both_numbers(numbers: Vec<i32>) -> bool {
    numbers[0] == numbers[1]
}

fn ask(flag: bool, names: Vec<String>) -> bool {
    names[0].contains(if flag { &names[1] } else { &names[2] })
}
