#![allow(unused)]

fn read(books: Vec<String>) -> usize {
    books[0].len()
}

fn read_again(books: Vec<String>) -> usize {
    (&books[0]).len()
}

fn more(books: Vec<String>) -> bool {
    !books.is_empty() && books[0].contains("Oak")
}

fn sharing(names: Vec<String>) -> String {
    names[0].to_string()
}

fn another_copy(mut names: Vec<String>) {
    names.push(names[0].to_string());
    println!("{names:?}");
}

fn yet_another(mut names: Vec<String>) {
    names.push(names[0].clone());
}

fn add_a_name(mut names: Vec<&str>) {
    names.push(names[0]);
}

fn add_to_list(mut names: Vec<String>, ready: bool) {
    if ready && !names.is_empty() {
        names.push(names[0].to_string());
    }
}

fn with_a_call(books: Vec<String>) -> bool {
    books[0].contains(&books[1])
}

fn as_a_slice(books: Vec<String>) {
    let name = books[0].as_str();
    println!("{name}");
}

fn look_through(books: Vec<String>) {
    let name = books[0].trim();
    println!("{name}");
}

fn look_up(name: String) -> bool {
    name[..].contains("a")
}

fn letters(name: String) -> bool {
    name[..].is_empty()
}

fn starts(name: &str, part: &str) -> bool {
    name[..].starts_with(part)
}

fn last_line(name: String) -> usize {
    name.trim().len()
}

fn on_a_shelf(shelves: Vec<Vec<i32>>, number: i32) -> bool {
    shelves[0].is_empty() || shelves[0].contains(&number)
}

fn with_a_number(scores: Vec<i32>) -> String {
    scores[0].to_string()
}

fn check_choice(books: Vec<String>) -> bool {
    books[0].contains({
        println!("{}", books.len());
        "John"
    })
}

fn by_reference(books: Vec<&String>) -> bool {
    books[0].contains("Book")
}

fn extra(books: Vec<&str>) -> String {
    books[0].to_string()
}
