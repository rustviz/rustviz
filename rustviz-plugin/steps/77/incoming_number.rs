#![allow(unused)]

fn see(x: &i32) {}

fn pass<'a>(other: &'a i32, x: &'a i32) -> &'a i32 {
    x
}

fn read_number(n: i32, incoming: &i32, change: bool) {
    let mut r = &n;
    let q = r;
    if change {
        r = incoming;
    }
    see(q);
    see(r);
}

fn pass_number(extra: i32, n: i32, incoming: &i32, change: bool) {
    let mut r = &n;
    let q = r;
    if change {
        r = incoming;
    }
    see(q);
    see(pass(&extra, r));
}
