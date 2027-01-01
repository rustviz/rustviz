#![allow(unused)]

fn make() -> String { String::new() }
fn r#type() -> String { String::new() }

fn moved() {
    let make = make();
}

fn field() {
    let make = Some(make());
}

fn keyword() {
    let r#type = r#type();
}
