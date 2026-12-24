fn observe(_: &i32) {}
fn second(flag: bool) {
    let y = 9;
    let x = 8;
    let mut c = &x;
    if flag {
        c = &y;
    } else {
        observe(c);
    }
}
fn first(flag: bool) {
    let y = 9;
    let x = 8;
    let mut c = &x;
    if !flag {
        observe(c);
    } else {
        c = &y;
    }
}

fn in_block(cond: bool) {
    let mut s = String::from("a");
    let mut other = String::from("b");
    let mut r = &mut other;
    if cond {
        { r = &mut s; }
    } else {
        drop(s);
    }
    r.push_str("!");
}

fn without_block(cond: bool) {
    let mut s = String::from("a");
    let mut other = String::from("b");
    let mut r = &mut other;
    if cond {
        r = &mut s;
    } else {
        drop(s);
    }
    r.push_str("!");
}
fn main() {}
