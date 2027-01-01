#![allow(unused)]

struct A;

impl A {
    fn first<'a>(a: &'static str, b: &'a str) -> &'a str { a }
}

fn choose(mut b: String) {
    let r = A::first("A", b.as_str());
    println!("{r}");
    let s = b;
}
