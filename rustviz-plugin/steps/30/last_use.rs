#![allow(unused)]

fn id(p: &i32) -> &i32 { p }

fn obligations(mut x: i32, s: String) {
    id(&x);
    let r;
    r = id(&x);
    let q: &i32 = {
        let v = s;
        id(&x)
    };
    x = 1;
}

fn closed(x: i32) {
    let r;
    {
        let y = x;
        let p = &y;
        r = id(p);
    }
    let after = x;
}
