#![allow(unused)]

fn braced(n: u8, a: String) {
    let r = match n {
        0 => { "none" }
        _ => { &a }
    };
    println!("{r}");
}

fn direct(n: u8, a: String) {
    let r = match n {
        0 => "none",
        _ => &a,
    };
    println!("{r}");
}

fn two_flags(print: bool, short: bool, a: String, b: String) {
    let r = if print {
        if short { &a } else { &b }
    } else {
        "none"
    };
    println!("{r}");
}
