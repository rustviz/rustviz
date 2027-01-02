#![allow(unused)]

fn trimmed(c: bool, a: String) {
    let r = if c { a.trim() } else { &a };
    println!("{r}");
}

fn annotated(c: bool, a: String) {
    let r: &str = if c { a.trim() } else { &a };
    println!("{r}");
}
