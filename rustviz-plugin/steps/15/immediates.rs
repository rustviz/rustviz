#![allow(unused)]

fn signed() -> i32 {
    ((- /* sign */ ((12))))
}

fn tail() -> i32 {
    return { (-(4)) };
}

fn fields(mut x: u8) {
    let v = (
        (), (()), ((false)), /* before */ (-(2)),
        { 3 }, { () }, (x = 1), { x = 2; },
    );
}

fn both(s: String) {
    let r = &s;
    let q = r;
    println!("{r} {q:?}");
}

fn unkept(s: String, v: Vec<u8>) {
    v;
    s;
}
