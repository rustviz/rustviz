#![allow(unused)]

fn copies(mut x: String) {
    let r = &x;
    let q = r;
    println!("{r} {q:?}");
    x = String::from("new");
}

fn still_needed(mut x: i32) {
    let r = &x;
    println!("{r}");
    let q = r;
    x = 5;
}

fn names(args: &str, n: &i32) {
    println!("{} {n}", args);
}

fn side(mut x: String) {
    let r = &x;
    println!("{x} {r}");
    let y = x;
}
