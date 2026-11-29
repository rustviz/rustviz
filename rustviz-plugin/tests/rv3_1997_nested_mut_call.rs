struct Pair {
    a: String,
    b: String,
}

fn push_x(s: &mut String) {
}

fn main() {
    let s = String::from("abc");
    let s2 = String::from("x");
    let mut b = Box::new(s2);
    if b.len() > 2 {
        let m2 = b.as_mut();
        if m2.len() > 2 {
            let m3 = &mut *m2; let p = Pair { a: (*b).clone(), b: String::from("hey") };
            push_x(b.as_mut());
            drop(s);
        }
    }
}
