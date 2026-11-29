struct Holder<'a> {
    r: &'a String,
    n: i32,
}

fn holder<'a>(s: &'a String) -> Holder<'a> {
    Holder { r: s, n: 0 }
}

fn main() {
    let s2 = String::from("ab");
    let mut r = &s2;
    if s2.len() > 1 {
    } else {
        let h = holder(&s2);
        match r.as_str() {
            "hi" | "ab" => {
                let Holder { r: r2, .. } = h;
            }
            _ => {}
        }
    }
}
