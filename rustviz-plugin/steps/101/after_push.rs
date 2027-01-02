#![allow(unused)]
fn pick<'a>(a: &'a String, b: &'a String) -> &'a String {
    if a.len() > b.len() {
        a
    } else {
        b
    }
}

fn both(c: bool, mut a: String, mut b: String) {
    let r = pick(&a, &b);
    if c {
        a.push('!');
    }
    b.push('!');
    println!("{a} {b}");
}
