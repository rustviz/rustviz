#![allow(unused)]

fn short(c: bool, d: bool, x: i32) {
    let x = { if c { let x = 1; } 2 };
    if d { let x = 3; }
}

fn next(c: bool, d: bool, a: String) {
    {
        let a = a.len();
        if c { let a = a; }
    } let a = a;
    if d { let a = a; }
}

fn both(c: bool, x: i32) {
    if c { let x = 1; } else { let x = 2; }
    let x = x;
}

fn same(mut letter: String, c: bool) {
    if c { let letter = letter; } else {
        let letter = String::new();
        let letter = letter.len();
        println!("{letter}");
    }
    letter = String::new();
}
