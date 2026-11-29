struct Holder<'a> {
    r: &'a String,
    n: i32,
}

fn holder<'a>(s: &'a String) -> Holder<'a> {
    Holder { r: s, n: 0 }
}

fn main() {
    let s2 = String::from("ab");
    let h = holder(&s2);
    let mut r = h.r;
    let Holder { r: r2, .. } = h;
    if s2.len() > 1 {
        if r2.is_empty() {
        } else {
            r = &s2;
        }
    }
}
