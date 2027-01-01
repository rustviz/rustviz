#![allow(unused)]

fn first(s: &String) -> &String {
    s
}

fn show(s: String, ready: bool) {
    let t = first(&s);
    if ready {
        println!("{t}");
    }
    let owned = s;
}

fn choose(a: String, b: String, ready: bool) {
    let t = if ready { first(&a) } else { first(&b) };
    println!("{t}");
}
