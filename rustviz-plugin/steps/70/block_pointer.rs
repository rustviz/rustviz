#![allow(unused)]

fn write(p: &mut i32, k: i32) {
    *p = k;
}

fn transfer(c: bool, mut n: i32) {
    if c {
        let r: &mut i32 = {
            let p = &mut n;
            &mut *p
        };
        *r = 2;
    }
}

fn receive(c: bool, mut n: i32) {
    write({
        let p = &mut n;
        &mut *p
    }, {
        let k = 1;
        k + 2
    });
    if c {
        n = 3;
    }
}

fn saved(c: bool, mut n: i32) {
    let r = { &n };
    if c {
        let n = *r;
    }
    n = 1;
}

fn on_name(c: bool, mut n: i32) {
    let p = &mut n;
    if c {
        match p { _ => () }
    }
    n = 3;
}
