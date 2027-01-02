#![allow(unused)]

fn both<'a>(x: &'a String, y: &'a String) -> &'a String { x }

fn leave() {
    let r;
    let copy;
    {
        let x = String::new();
        let y = String::new();
        r = both(&x, &y);
        copy = r;
    }
    let after = 1;
}
