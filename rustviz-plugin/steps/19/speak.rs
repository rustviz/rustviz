#![allow(unused)]

fn add_one(mut x: i32) {
    let r = &mut x;
    *r += 1;
    println!("{r}");
    x = 0;
}

fn at_once(mut text: String) {
    let r = &mut text;
    let q = &*r;
    println!("{r} {q}");
    r.push('!');
}

fn twice(r: &mut i32) {
    println!("{r} {r:?}");
    *r = 2;
    println!("{0} {0}", r);
}

fn show_then_write(r: &mut String) {
    r.push({
        println!("{r}");
        '!'
    });
}

fn line(mut n: i32) -> String {
    let first = &mut n;
    let last = &mut *first;
    let result = format!("{last}");
    n = 8;
    result
}

fn same_spelling(mut n: i32) {
    let r = &mut n;
    let r = &mut *r;
    eprintln!("{r:?}");
}
