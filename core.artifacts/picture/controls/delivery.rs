fn shared<'a>(mut y: &'a String, z: &'a String) {
    let h: &String = &y;
    y = z;
    drop(h);
    drop(y);
}

fn slot(y: &String) {
    let h = &y;
    drop(h);
}

fn direct(y: &String) {
    let h: &String = &*y;
    drop(h);
}

fn exclusive(mut y: &mut String) {
    let h: &mut String = &mut y;
    h.clear();
}

fn flexible(mut s: String) {
    let r: &String = &mut s;
    drop(r);
}

fn reserved(mut a: String, mut b: String) {
    let mut r = &mut a;
    let p = &mut *r;
    r = &mut b;
    let q = &mut *r;
    drop((p, q));
}

fn main() {}
