#![allow(unused)]

fn long_name(n: i32, name: String) {
    if n > 0 && name.len() > 3 {
        println!("{name}");
    } else {
        println!("{n}");
    }
}

fn save(c: bool, s: String) {
    let ok = c && keep(s);

    println!("{ok}");
}

fn request_name(name: String, n: i32) -> bool {
    name.is_empty() || n == 2
}

fn ready(a: bool, b: bool, c: bool) -> bool {
    a && (b || !c)
}

fn keep(s: String) -> bool {
    s.len() > 2
}
