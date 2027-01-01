#![allow(unused)]

fn move_it(r: &mut i32) {
    let q = {
        r
    };
    *q = 8;
}

fn lend_it(r: &mut i32) {
    let q: &mut i32 = {
        r
    };
    *q = 8;
    *r = 9;
}

fn inner(mut x: i32) {
    let q: &mut i32 = {
        let r = &mut x;
        r
    };
    *q = 7;
    let y = x;
}

fn onward(mut text: String) {
    let pen = {
        let first = &mut text;
        &mut *first
    };
    pen.push('!');
}

fn still_used(mut text: String) {
    let pen: &mut String = {
        let first = &mut text;
        let empty = String::new();
        first
    };
    *pen = String::new();
}
