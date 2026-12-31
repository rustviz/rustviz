#![allow(unused)]
fn two_names(c: bool) {
    let r = {
        if c {
            let r = &c;
            r;
        }
        0
    };
    let n = r;
}

fn different_blocks(n: u8) {
    let x = {
        match n {
            0 => { let x = 1; }
            _ => { let x = 2; }
        }
        3
    };
}

fn at_once(c: bool, x: i32) {
    if c {
        let x = 1;
    }
}
