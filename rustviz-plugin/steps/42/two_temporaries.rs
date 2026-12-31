#![allow(unused)]

fn append_twice(mut a: String, b: String) {
    String::from("first");
    a.push_str(&b.clone());
    a.push_str(&a.clone());
    String::from("last");
    let after = a;
}
