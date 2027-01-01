#![allow(unused)]

fn mark(n: i32) -> i32 { n }
fn new_title(n: i32) -> String { String::from("Rust") }

fn replace(mut price: i32) {
    let r = &mut price;
    let old = &*r;
    *r = mark(
        1
    );
}

fn replace_title(mut book: String) {
    let r = &mut book;
    let old = &*r;
    *r = new_title(
        2
    );
}

fn update(mut price: i32) {
    let r = &mut price;
    let old = &mut *r;
    *r += mark(
        3
    );
}

fn waiting(r: &mut i32) {
    let child = &mut *r;
    *child = mark(
        4
    );
}

fn read_first(mut price: i32) {
    let r = &mut price;
    let result = (*r
    );
}

fn read_later(mut price: i32) {
    let r = &price;
    let result = (*(r
    )
    );
}

fn read_exclusive(mut price: i32) {
    let r = &mut price;
    let result = (*(r
    )
    );
}
