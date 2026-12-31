#![allow(unused)]

fn after(x: String, s: String) {
    let r = {
        let y = s;
        &x
    };
    let taken = x;
}

fn changed(mut x: String, next: String) {
    let r = &x;
    let q = r;
    x = next;
}

fn ended() {
    let r: &i32;
    {
        let n = 1;
        r = &n;
        let copy = n;
    }
}

fn moved(mut x: String, next: String) {
    let r = &x;
    let y = x;
    x = next;
}

fn same_slot(mut x: String) {
    let r: &String = &x;
    x = x;
}

fn several(mut n: i32) {
    let mut r = &n;
    n = 2;
    n = 3;
}
