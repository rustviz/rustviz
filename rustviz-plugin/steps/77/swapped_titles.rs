#![allow(unused)]

fn first<'a>(left: &'a str, right: &'a str) -> &'a str {
    left
}

fn announce(a: String, b: String, swap: bool) {
    let title = if swap {
        first(&b, &a)
    } else {
        first(&a, &b)
    };
    println!("{title}");
}
