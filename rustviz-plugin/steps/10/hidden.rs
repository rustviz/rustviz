#![allow(unused)]

fn selected(mut x: String) {
    let r = &x;
    {
        let x = 4;
        let r = &x;
    }
    let q = r;
    {
        let r = 3;
        let y = x;
    }
}

fn inner() {
    let r: &i32;
    {
        let x = 8;
        r = &x;
        let r = 9;
    }
}
