#![allow(unused)]

fn take(p: &mut i32) {}

fn late(c: bool, source: String) {
    let r;
    if c {
        r = &source;
        println!("{r}");
    }
    let s = source;
}

fn through(c: bool, mut x: i32) {
    let p: &mut i32;
    if c {
        p = &mut x;
        *p += 1;
    }
    x = 2;
}

fn mixed(c: bool, mut n: i32) {
    let p = &mut n;
    if c {
        let q = p;
        *q = 1;
    } else {
        n = 2;
    }
    let final_value = n;
}

fn read_or_write(k: u8, mut n: i32) {
    let p = &mut n;
    match k {
        0 => {
            let original = n;
        }
        1 => n += 1,
        2 => {
            let q = &n;
        }
        _ => *p = 0,
    }
    let after = n;
}

fn move_pointer(c: bool, p: &mut i32) {
    if c {
        let q = p;
    }
    let end = 1;
}
