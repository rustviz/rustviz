fn another_value(c: bool, a: i32, b: i32) {
    let mut p = &a;
    if c {
        let before = *p;
        p = &b;
        let after = *p;
    }
}

fn another_arm(c: bool, k: u8, a: i32) {
    let p = &a;
    match k {
        0 => {
            if c {
                let n = *p;
            }
        }
        _ => {
            let n = *p;
        }
    }
}

fn add(n: i32, m: i32) -> i32 { n + m }

fn one_operand(c: bool, mut pages: i32, extra: i32) {
    let r = &mut pages;
    if c {
        *r = add(
            extra,
            *r
        );
    }
    let after = pages;
}

fn after_either(c: bool, mut n: i32, mut m: i32) {
    let p = if c { &mut n } else { &mut m };
    *p += 1;
}
