#![allow(unused)]
fn initials(first: bool) {
    let mut a = String::new();
    let mut b = String::new();
    let r = if first {
        &a
    } else {
        &b
    };
    println!("{r}");
    a.push('a');
    b.push('b');
}

fn next(c: bool, mut left: String, mut right: String) {
    let s;
    s = if c { &mut left } else { &mut right };
    *s = String::new();
    s.push('!');
    println!("{s}");
    left.push('l');
    right.push('r');
}
