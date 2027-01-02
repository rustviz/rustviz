#![allow(unused)]

fn first<'a>(a: &'a str, b: &'a str) -> &'a str {
    a
}

fn announce(a: String, b: String, c: String, add: bool) {
    let mut title = first(&a, &b);
    if add {
        title = first(title, &c);
    }
    println!("{title}");
}
