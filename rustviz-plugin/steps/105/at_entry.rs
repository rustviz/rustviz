#![allow(unused)]

fn both_if(m: bool, n: bool, e: i32) {
    let q = &e;
    if m {
        if n {
            println!("{q}");
        } else {
            println!("no");
        }
    } else {
        println!("{q}");
    }
}

fn outer_match(i: i32, n: bool, e: i32) {
    let q = &e;
    match i {
        0 => {
            if n {
                println!("{q}");
            } else {
                println!("x");
            }
        }
        _ => {
            println!("{q}");
        }
    }
}

fn inner_match(i: i32, n: bool, e: i32) {
    let q = &e;
    if n {
        match i {
            0 => {
                println!("{q}");
            }
            _ => {}
        }
    } else {
        println!("{q}");
    }
}

fn one_line(m: bool, n: bool, e: i32) {
    let q = &e;
    if m { if n { println!("{q}"); } else { println!("no"); } } else { println!("{q}"); }
}
