#![allow(unused)]

struct Order {
    price: i32,
    day: i32,
}

fn show(book: &String, page: i32, day: i32) -> i32 { page }
fn next(page: i32) -> i32 { page }
fn pick(price: i32, day: i32) -> i32 { price }

fn count(name: String) -> i32 {
    let n = 3;
    n
}

fn waiting(day: i32) {
    let mut book = String::from("Rust");
    let page = show(
        &book,
        next(
            day
        ),
        day
    );
    let done = day;
}

fn assigned(day: i32) {
    let mut fresh;
    let mut price = 1;
    let r = &price;
    fresh = pick(
        1,
        day
    );
    price = pick(
        1,
        day
    );
    let done = day;
}

fn printed(day: i32) {
    let mut price = 2;
    println!(
        "{} {}",
        price,
        day
    );
    let done = day;
}

fn order(day: i32) {
    let order = Order {
        price: 2,
        day: day
    };
    let done = order;
}

fn returned(name: String) -> String {
    let day = 1;
    return name;
}

fn grouped() {
    let mut name = String::from("Ada");
    let view = (
        &name
    );
    let day = 1;
}

fn unkept() {
    String::from(
        "Rust"
    )
    ;
}

fn quoted(day: i32) {
    let text = String::from("
);
"); // );
    let done = day;
}

fn signature(
    day: i32
)
{
}

fn both(book: &String, other: &String) -> i32 { 1 }

fn twice(day: i32) {
    let mut book = String::from("Rust");
    let page = both(
        &book,
        &book
    );
    let done = day;
}

fn shelve(title: String, day: i32) -> i32 {
    let mut book = String::from("Rust");
    let shelf = (
        title,
        // Both rows of a comment and
        // of a string count as well.
        String::from("A
            B"),
        next(day),
        day,
    );
    let page =
        show(
            &book,
            2,
            day,
        )
        + day
        /* So does
           this. */
        - 1;
    let done = shelf;
    page
}

fn replaced(day: i32) {
    let title = String::from("Ada");
    let mut book = (String::from("Rust"), 1);
    book = (
        title,
        day,
    );
    let mut name = String::from("Eve");
    name = keep(
        name,
        day,
    );
    let done = day;
}

fn keep(
    name: String,
    day: i32,
) -> String {
    name
}

fn choose(price: &i32, day: i32, page: i32) -> i32 { page }

fn repeated(day: i32) {
    let mut price = 2;
    let page = choose(&price, day, day);
    price = 3;
}

fn same(mut name: String) -> String {
    name = name
    ;
    name
}

fn later(mut name: String) {
    let view;
    view =
        &name
    ;
    let day = 1;
}

fn lent(name: String) {
    let first =
        &name
    ;
    let view;
    view =
        &name
    ;
    let day = 1;
}
