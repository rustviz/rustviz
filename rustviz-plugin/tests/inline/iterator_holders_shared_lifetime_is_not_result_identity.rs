// The two bodies return the same input, but only the first signature ties both.
fn always_first_tied<'a>(a: &'a str, _b: &'a str) -> &'a str {
    a
}

fn always_first_free<'a, 'b>(a: &'a str, _b: &'b str) -> &'a str {
    a
}

fn main() {
    let a = String::from("left");
    let mut b = String::from("right");
    let r1 = always_first_free(&a, &b);
    b.push('!');
    let _ = r1.len();
    let r2 = always_first_tied(&a, &b);
    let _ = r2.len();
    b.push('?');
}
