#![allow(unused)]

fn longest<'a>(x: &'a str, y: &'a str) -> &'a str {
    if x.len() > y.len() { x } else { y }
}

fn choose(mut string1: String) {
    let mut string2 = "xyz";
    let result = longest(string1.as_str(), string2);
    println!("{result}");
    let gone = string1;
}
