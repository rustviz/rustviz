#![allow(unused)]

fn across(mut s: String) -> String {
    let pen: &mut String;
    {
        let r = &mut s;
        pen = &mut *r;
    }
    pen.push_str("!");
    s
}

fn bridge(mut text: String) {
    let first = &mut text;
    let last: &mut String;
    {
        let middle = &mut *first;
        last = &mut *middle;
    }
    last.push_str("!");
    first.push_str("?");
}

fn pair(a: (), b: ()) {}

fn earlier(mut s: String) {
    let pen: &mut String;
    pair({ pen = &mut s; }, {
        pen.push_str(".");
    });
}

fn later(mut s: String) {
    let pen: &mut String;
    pair(pen = &mut s, {
        pen.push_str(".");
    });
}

fn external(p: &mut String) {
    let q: &mut String;
    {
        let r = p;
        q = &mut *r;
    }
    q.push_str("!");
}

fn readers(mut x: i32) {
    let a;
    let b;
    {
        let r = &mut x;
        a = &*r;
        b = &*r;
    }
    println!("{a} {b}");
}
