#![allow(unused)]

fn count(mut values: Vec<usize>) {
    let before = &values;
    values.push(
        values.len()
    );
}

fn named(mut s: String, push_str: u8) {
    let mut view = s.as_str();
    s.push_str({
        let number = push_str;
        "!"
    });
}
