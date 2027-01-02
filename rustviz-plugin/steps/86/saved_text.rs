#![allow(unused)]

fn page(s: &String) -> &String { s }

fn copy(c: bool, a: String) {
    let saved = &a;
    let r = if c { saved } else { "none" };
    println!("{r}");
}

fn read(c: bool, a: String) {
    let r = if c {
        "none"
    } else {
        { page(&a) }
    };
    println!("{r}");
}
