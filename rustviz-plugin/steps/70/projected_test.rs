#![allow(unused)]

fn decide(mut ok: bool) {
    let p = &mut ok;
    if !*p {
        *p = true;
    }
    ok = true;
}

fn choose(mut k: u8) {
    let p = &mut k;
    match *p {
        0 => k = 2,
        _ => k = 0,
    }
    k = 1;
}

fn turn(mut k: u8, x: bool) {
    let p = &mut k;
    if x {
        match *p {
            0 => k = 2,
            1 => *p = 0,
            _ => (),
        }
    }
}

fn last(mut k: bool) {
    let p = &mut k;
    let q = &*p;
    if let false = *p {
        *p = true;
    } else {
        let z = *q;
    }
}

fn stale(mut k: bool) {
    let p = &mut k;
    let q = &mut *p;
    match *p {
        true => k = false,
        false => (),
    }
    k = true;
}
