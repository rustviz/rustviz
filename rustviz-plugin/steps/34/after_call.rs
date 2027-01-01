#![allow(unused)]

fn id(x: &String) -> &String { x }

fn share(mut s: String) {
    let z: &str = id(&s);
    let q = z;
    s = String::from("new");
}

fn later(mut s: String) {
    let p = id(&s);
    let z: &str = p;
    println!("{z}");
    let moved = s;
}
