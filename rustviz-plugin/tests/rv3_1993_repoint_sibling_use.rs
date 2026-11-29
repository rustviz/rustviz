struct Holder<'a> {
    r: &'a String,
    n: i32,
}

fn take_gen<T>(_t: T) {}

fn holder<'a>(s: &'a String) -> Holder<'a> {
    Holder { r: s, n: 0 }
}

fn main() {
    let s = String::from("hey");
    let s2 = String::from("ab");
    let mut h = holder(&s2);
    println!("{}", s);
    let mut r = h.r;
    r = h.r;
    take_gen(r);
    println!("{} {}", s2, s);
    let Holder { r: r2, .. } = h;
    if s2.len() > 1 {
        let c = move || s.len();
    } else {
        if r2.is_empty() {
            println!("{}", r);
        } else {
            let x2 = s2.as_str();
            r = &s2;
            let r3 = r2;
        }
    }
}
