fn owner(key: u8, mut book: String, other: String) {
    let r;
    match key {
        0 => {
            let saved = book;
            r = &other;
        }
        1 => r = &book,
        _ => r = &other,
    }
    println!("{r}");
    book = String::new();
}

fn pointer(key: u8, mut a: i32, b: i32) {
    let mut p;
    let x;
    match key {
        0 => {
            p = &mut a;
            x = &*p;
        }
        1 => {
            p = &mut a;
            let saved = p;
            x = &b;
        }
        _ => x = &b,
    }
    let n = *x;
}

fn both(key: u8, mut a: i32, b: i32, mut c: i32) {
    let mut p;
    let x;
    let y;
    match key {
        0 => {
            p = &mut a;
            x = &*p;
            y = &mut c;
        }
        1 => {
            p = &mut a;
            y = &mut *p;
            x = &b;
        }
        _ => {
            x = &b;
            y = &mut c;
        }
    }
    let n = *x;
    *y += n;
}

fn two_dates(key: u8, mut a: i32, mut b: i32, mut c: i32, mut d: i32) {
    let p = match key {
        0 => &mut c,
        1 => &mut a,
        2 => &mut b,
        _ => &mut d,
    };
    *p += 1;
    println!("{a} {b}");
    println!("{c} {d}");
}

fn earlier(c: bool, mut n: i32) {
    let x;
    if c {
        let p = &mut n;
        x = &*p;
    } else {
        x = &n;
    }
    let before = *x;
    let seen = n;
    n += 1;
}

fn exclusive(c: bool, mut n: i32) {
    let x;
    if c {
        x = &n;
    } else {
        let p = &mut n;
        x = &*p;
    }
    let before = *x;
    let q = &mut n;
}
