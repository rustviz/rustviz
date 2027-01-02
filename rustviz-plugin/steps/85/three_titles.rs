#![allow(unused)]

fn choose<'a>(x: &'a String, y: &'a String) -> &'a String {
    if x.len() > y.len() { x } else { y }
}

fn label(n: u8, a: String, b: String, c: String, d: String, mut other: String) {
    let shown = match n {
        0 => &a,
        1 => choose(&b, &c),
        _ => &d,
    };
    let w = choose(shown, &other);
    println!("{w}");
    other.push('!');
}
