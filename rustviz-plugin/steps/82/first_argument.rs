#![allow(unused)]

fn print_number(page: &i32, changed: bool) {}

fn print_text(name: &str, changed: bool) {}

fn first_page(page: &i32, a: bool, b: bool) {
    print_number(page, a && b);
}

fn first_title(a: bool, b: bool) {
    print_text("New", a && b);
}

fn another_title(a: bool, b: bool) {
    let mut name = "Title";
    print_text(name, a || {
        name = "Book";
        b
    });
    print_text(name, true);
}
