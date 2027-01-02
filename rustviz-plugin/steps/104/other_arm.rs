#![allow(unused)]

fn shadow_in_arm(cond: bool, mut x: String) {
    if cond {
        let x: i32 = 42;
        println!("{x}");
    } else {
        x.push_str("!");
    }
    println!("{x}");
}

fn one_row(c: bool, mut x: String) {
    if c { let x = String::from("i"); println!("{x}"); } else { x.push_str("!"); }
    println!("{x}");
}

fn without_else(cond: bool, mut x: String) {
    if cond {
        x.push_str("1");
        let x = String::from("inner");
        println!("{x}");
    }
    println!("{x}");
}
