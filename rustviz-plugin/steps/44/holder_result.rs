#![allow(unused)]

fn pair<'a>(x: &'a str, y: &'a str, ready: ()) -> &'a str { x }

fn read(mut s: String) {
    let p = &s;
    let q = p;
    let r = pair(p, q, {

    });
    let copy = r;
    println!("{copy}");
    s.push_str("!");
}
