fn cross(b: bool, x: &mut String, y: &mut String) {
    let t = if b { (&mut *x, &mut *y) } else { (&mut *y, &mut *x) };
    t.0.push('!');
    t.1.push('?');
}

fn parallel(b: bool, x: &mut String, y: &mut String) {
    let t = if b { (&mut *x, &mut *y) } else { (&mut *x, &mut *y) };
    t.0.push('!');
    t.1.push('?');
}

fn combined(b: bool) {
    let mut s1 = String::from("hello");
    let mut s2 = String::from("world");
    let t = match b {
        true => (&mut s1, &mut s2),
        false => (&mut s2, &mut s1),
    };
    t.0.push('!');
    t.1.push('?');
}

fn main() {}
