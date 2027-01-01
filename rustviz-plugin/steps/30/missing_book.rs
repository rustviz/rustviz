#![allow(unused)]
fn read(book: String) {}

fn choose(p: Option<String>, x: String, y: String) {
    read(if let None = p {
        x
    } else {
        y
    });
    let q = p;
}
