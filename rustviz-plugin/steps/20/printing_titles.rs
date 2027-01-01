#![allow(unused, unused_parens)]
fn page() {
    println!("{}", 7);
}
fn chapter() -> String {
    format!("{} {}", "Chapter", (12usize))
}
fn book(title: String) {
    println!("{} {} {}", 5, title, "books");
    println!("{title} {}", r#"ends"#);
    println!("{chapter}: {title}", chapter = &((7)),);
    eprintln!("{title} {name} {number}", name = "Part", number = 8);
    print!("{} {} ", "Book", &&3);
}
fn library(a: String, b: String) {
    let books = vec![a, b];
    println!("{} {} {books:?}", books.len(), "books");
    println!("{} {:?} {} {}", "two", books, "or", 3);
}
fn titles(a: String, b: String) {
    let books = vec![format!("{} {}", "First", a), format!("{} {}", 2, b)];
    println!("{} {books:?}", "Titles");
}
fn weight(boxes: i32) {
    println!("{} {} {}", 5, boxes + 1, 10);
    println!("{0} {1} {0}", 1, boxes);
    println!("{x} {y} {z}", x=5, y=boxes, z=6);
}
fn notes(a: String, b: String) {
    println!("{} {:?} {}", "Both:", vec![&a,&b], 0xau32);
    let titles = vec![a,b];
}
fn numbered(a: String) {
    let title = format!("{} {}", "Part", 2);
    let books = vec![a,title];
    println!("{books:?} {}", /* mark */ &mut 3);
}
