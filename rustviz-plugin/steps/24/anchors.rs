#![allow(unused)]

const ONE: i8 = 1;

fn literal(n: i8, x: String) -> String {
    match n {
        -1 => x,
        _ => String::new(),
    }
}

fn constant(n: i8, x: String) -> String {
    match n {
        ONE => x,
        _ => String::new(),
    }
}

fn minus(n: i8, x: String) -> String {
    if let -1 = n {
        String::new()
    } else {
        x
    }
}
