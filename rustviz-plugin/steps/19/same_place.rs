#![allow(unused)]

fn through_a_reader(mut x: i32) -> i32 {
    let r = &x;
    let q = &*r;
    let n = *q;
    x = n + 1;
    x
}

fn through_a_writer(mut x: i32) -> i32 {
    let r = &mut x;
    let q = &*r;
    let n = *q;
    *r = n + 1;
    x
}

fn show(q: &i32) {
    println!("{q}");
}

fn copies(mut x: i32) {
    let r = &x;
    let a = r;
    let b = &*a;
    show(a);
    show(&*b);
    x = 2;
}

fn short_name(mut s: String) {
    let q;
    {
        let r = &s;
        q = &*r;
    }
    println!("{q}");
    s.push('!');
}

fn slice(text: &str) {
    let q = &*text;
    println!("{q}");
}
