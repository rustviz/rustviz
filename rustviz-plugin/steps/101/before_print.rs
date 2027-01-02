#![allow(unused)]

fn sometimes(c: bool, mut a: String, b: String) {
    let r = &a;
    if c {
        a.push('!');
    }
    println!("{a} {b}");
}

fn either(c: bool, mut a: String, b: String) {
    let r = &a;
    if c {
        a.push('!');
    } else {
        a = String::new();
    }
    println!("{a} {b}");
}
