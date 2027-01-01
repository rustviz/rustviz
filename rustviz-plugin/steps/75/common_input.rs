#![allow(unused)]

fn choose<'a>(a: &'a str, b: &'a str) -> &'a str {
    a
}

fn print_title(a: String, mut b: String, first: bool) {
    let p = if first { &a } else { &b };
    let title = choose(p, &b);
    println!("{title}");
    b.push('!');
}
