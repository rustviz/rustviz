#![allow(unused)]

fn first<'a>(x: &'a String, y: &String) -> &'a String {
    println!("{y}");
    x
}

fn binding(a: String, b: String, c: bool) {
    let r = &b;
    let mut p = r;
    println!("{p}");
    let mut q = first(&a, r);
    if c {
        p = &a;
        q = p;
    }
    println!("{q}");
}

fn temporary(a: String, b: String, c: bool) {
    let r = &b;
    let mut p = r;
    println!("{p}");
    let mut q;
    q = first(&a, r);
    if c {
        p = &a;
        q = p;
    }
    println!("{q}");
}
