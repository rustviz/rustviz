#![allow(unused)]

fn say(t: &str) {}

fn first(v: Vec<String>) {
    let r: &str = &v[0];
    println!("{r}");
}

fn read(v: Vec<String>) {
    say(&v[0]);
}

fn later(v: Vec<String>) {
    let r: &str;
    r = &v[0];
    println!("{r}");
}
