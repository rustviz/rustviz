#![allow(unused)]

fn first<'a>(red: &'a String, blue: &String) -> &'a String {
    red
}

fn either<'a>(red: &'a String, blue: &'a String, ready: bool) -> &'a String {
    if ready { red } else { blue }
}

fn heading(name: &str) -> &str {
    name.trim()
}

fn by_reference(name: String) {
    println!("{}", &name);
}

fn title(name: String) {
    println!("{}", name.as_str());
}

fn trimmed(name: String) {
    println!("{}", name.trim());
}

fn nested(name: String) {
    println!("{}", heading(&name));
}

fn from_a_call(red: String, blue: String) {
    println!("{}", first(&red, &blue));
}

fn first_only(red: String, blue: String) {
    println!(
        "{} {}",
        first(&red, &blue),
        blue.len()
    );
}

fn both_names(red: String, blue: String, ready: bool) {
    println!(
        "{} {}",
        either(&red, &blue, ready),
        blue.len()
    );
}

fn printed_twice(name: String) {
    println!("{title} {title}", title = name.trim());
}

fn several_lines(name: String) {
    println!(
        "{} {} {}",
        name,
        heading(&name),
        name.as_str()
    );
}

fn part_of_a_word(name: String) {
    println!("{}", &name[..1]);
}

fn text_of_a_book(name: String) {
    println!("{}", &name[..]);
}

fn during_a_test(name: String, ready: bool) {
    if ready && !name.is_empty() {
        println!("{}", name.trim());
    }
}

fn one_name(red: String, blue: String, ready: bool) {
    let title = if ready { &red } else { &blue };
    println!("{}", heading(title));
}

fn both_inputs(red: String, blue: String) {
    println!("{}", first(&red, first(&blue, &red)));
}

fn a_new_title(red: String, blue: String) -> String {
    format!("Title: {}", first(&red, &blue))
}

fn a_new_word(mut name: String) {
    println!("{}", name.trim());
    name.clear();
}
