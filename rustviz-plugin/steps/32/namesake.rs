#![allow(unused)]

fn as_str(s: &String) -> &str { "elsewhere" }

fn separate(mut s: String) {
    let a = s.as_str();
    let b = as_str(&s);
    println!("{a} {b}");
    let moved = s;
}
