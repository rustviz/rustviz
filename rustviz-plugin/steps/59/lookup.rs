#![allow(unused)]

fn read(p: &String) {}
fn send(x: String) {}

fn inside(mut x: String, c: bool) {
    let p = &x;
    let x = 4;
    if c {
        read(p);
    }
    println!("{x}");
}

fn lost(mut x: String, c: bool) {
    let p = &x;
    let p = 4;
    if c {
        x = String::new();
    }
    println!("{p}");
}

fn outer(c: bool, a: String, b: String) {
    let a = if c {
        &a
    } else {
        send(a);
        &b
    };
    read(a);
}

fn two(c: bool, a: String, b: String) {
    let a = if c {
        &a
    } else {
        &b
    };
    read(a);
}

fn layers(c: bool, mut n: i32) {
    if c {
        let n = n + 1;
        {
            let n = n * 2;
            println!("{n}");
        }
        println!("{n}");
    } else {
        let n = 1;
        println!("{n}");
    }
    n = 2;
}
