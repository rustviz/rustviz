#![allow(unused)]

fn longest<'a>(x: &'a str, y: &'a str) -> &'a str {
    if x.len() > y.len() { x } else { y }
}

fn print(c: bool, a: String, b: String) {
    let r = if c {
        longest(&a, &b)
    } else {
        let n = b.len();
        println!("{n}");
        &b
    };
    println!("{r}");
}
