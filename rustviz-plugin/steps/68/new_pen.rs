#![allow(unused)]

fn remember(mut a: String, mut b: String) {
    let mut pen = &mut a;
    let old = pen.trim();
    pen = &mut b;
    println!("{old}");
    // A push on a here would be too early.
    pen.push('?');
    a.push('!');
}
