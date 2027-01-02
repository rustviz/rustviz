#![allow(unused)]

fn keep(s: String) -> String { s }

fn receipts(mut x: String, y: String) {
    let old = x;
    x = keep(old);
    x = x;
    x = y;
    keep(String::from(
        "amber"
    ));
}

fn borrow(s: &mut String) {}
fn empty() {}
fn nested(s: &mut &String) {}
