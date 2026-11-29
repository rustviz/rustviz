struct Pair {
    a: String,
    b: String,
}

fn main() {
    let s = String::from("abc");
    let s2 = String::from("x");
    let mut b = Box::new(s2);
    if b.len() > 2 {
        let m2 = b.as_mut();
        if m2.len() > 2 {
            let m3 = &mut *m2; let p = Pair { a: (*b).clone(), b: String::from("hey") };
            drop(s);
        }
    }
}

fn branch_uses(c: bool) {
    let s = String::from("abc");
    let s2 = String::from("x");
    let mut b = Box::new(s2);
    if b.len() > 2 {
        let m2 = b.as_mut();
        if m2.len() > 2 {
            let m3 = &mut *m2;
            if c {
                m3.push('!');
            } else {
                m3.push('?');
            }
            let p = Pair { a: (*b).clone(), b: String::from("hey") };
            drop(s);
        }
    }
}
