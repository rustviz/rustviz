#![allow(unused)]

fn second_arm(k: u8, mut x: String) {
    match k {
        0 => {
            x.push_str("0");
        }
        1 => {
            let x = String::from("mid");
            println!("{x}");
        }
        _ => {
            x.push_str("2");
        }
    }
    println!("{x}");
}

fn nested(c1: bool, c2: bool, mut x: String) {
    if c1 {
        if c2 {
            let x = String::from("deep");
            println!("{x}");
        } else {
            x.push_str("a");
        }
    } else {
        x.push_str("b");
    }
    println!("{x}");
}

fn already_borrowed(cond: bool, mut x: String) {
    let w = x.trim();
    if cond {
        let x = String::from("inner");
        println!("{w} {x}");
    } else {
        println!("{x}");
    }
    println!("{x}");
}
