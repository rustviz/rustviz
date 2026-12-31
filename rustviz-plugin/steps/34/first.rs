#![allow(unused)]

fn first(s: &str) -> &str { s }
fn see(text: &str, u: ()) {}

fn view(mut s: String) {
    let r = first(&s);
    see(r, {
        let before = 1;
    });
    let gone = s;
}

fn direct(mut x: String) {
    let v: &str = &x;
    let shown = v;
    let moved = x;
}
