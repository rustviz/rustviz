struct Holder<'a> {
    r: &'a String,
    n: i32,
}

fn main() {
    let o = Some(String::from("ab"));
    let Some(ref s2) = o else { return };
    let h = Holder { r: s2, n: 0 };
    let mut r = h.r;
    let Holder { r: r2, .. } = h;
    if s2.len() > 1 {
        if r2.is_empty() {
        } else {
            r = &String::new();
        }
    }
}
