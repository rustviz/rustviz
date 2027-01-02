#![allow(unused)]

fn compare(left: &String, right: &String) {
    println!("{left} {right}");
}

fn open(a: String, b: String, first: bool, last: bool) {
    compare(
        if first { &a } else { &b },
        match last {
            true => &b,
            _ => &a,
        },
    );
}
