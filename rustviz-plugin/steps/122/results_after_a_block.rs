#![allow(unused)]

fn retired(mut a: String) {
    let word;
    {
        let p = &mut a;
        word = p.trim();
    }
    println!("{word}");
}

fn through(mut a: String) {
    let word;
    {
        let p = &mut a;
        word = first(&*p);
    }
    println!("{word}");
}

fn first(s: &String) -> &String { s }

fn new_value(mut a: String, mut b: String) {
    let mut p = &mut a;
    let word = p.trim();
    p = &mut b;
    println!("{word}");
    println!("{p}");
}

fn in_arm(mut a: String, c: bool) {
    let word = if c {
        let p = &mut a;
        p.trim()
    } else {
        "hello"
    };
    println!("{word}");
}

fn retired_then_test(mut a: String, c: bool) {
    let word;
    {
        let p = &mut a;
        word = p.trim();
    }
    if c { println!("{word}"); }
    else
    {
        println!("{a}");
    }
}
