#![allow(unused)]

fn same(mut a: String, c: bool, mut b: String) {
    let r: &String;
    r = match c {
        true => {
            take(b);
            &a
        }
        false => &a,
    };
    show(r)
}

fn take(text: String) {}
fn show(text: &String) {}
