#![allow(unused)]
fn title() -> String { String::from("Rust") }

fn through(mut book: String) {
    let p = &mut book;
    let old = &*p;
    *p = (
        title()
    );
}

fn update(mut count: i32) {
    let p = &mut count;
    let old = &*p;
    *p += (
        1
    );
}
