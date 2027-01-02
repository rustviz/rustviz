#![allow(unused)]

fn first<'a>(a: &'a str, b: &'a str) -> &'a str {
    a
}

fn announce(a: String, b: String, show: bool) {
    let title = first(&a, &b);
    let flag = &show;
    match *flag {
        true => println!("{title}"),
        false => {}
    }
}
