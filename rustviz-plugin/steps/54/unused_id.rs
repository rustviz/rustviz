#![allow(unused)]

fn id(r: &mut String) -> &mut String {
    r
}

fn main() {
    let mut s = String::from("Ada");
    id(&mut s);
    let name = s;
}

fn saved(mut s: String) {
    let p = id(&mut s);
    let old = s;
}
