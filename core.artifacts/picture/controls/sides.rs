//! One fork is seen through a tuple, both fields and a reference.
fn borrow(mut p: (String, u32)) {
    let v = &mut p;
    if v.1 == 0 {
        v.0.clear();
        p.1 = 5;
    }
    drop(p);
}

// Several pairs agree on an input. Different pairs can still merge.
fn alternatives(x: String, y: String, z: String, turn: u8) {
    let (r,s) = match turn {
        0 => (&x, &y),
        1 => (&x, &z),
        _ => (&y, &z),
    };
    let _ = (r.len(), s.len());
    drop((z, y, x));
}
