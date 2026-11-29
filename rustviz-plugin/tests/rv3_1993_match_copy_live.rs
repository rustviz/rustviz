struct Holder<'a> {
    r: &'a String,
    n: i32,
}

fn holder<'a>(s: &'a String) -> Holder<'a> {
    Holder { r: s, n: 0 }
}

fn run(value: &str) {
    let s2 = String::from(value);
    let r = &s2;
    if s2.len() > 8 {
    } else {
        let h = holder(&s2);
        match r.as_str() {
            "hi" | "ab" => {
                let Holder { r: r2, .. } = h;
                println!("{}", r2);
            }
            "third" => {
                println!("{}", h.r);
            }
            _ => {
                let r3 = &s2;
                println!("{}", r3);
            }
        }
    }
}
