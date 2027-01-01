#![allow(unused)]

fn twice(c: bool, r: &mut String) {
    if c {
        add(r, {
            let n = 2;
            n
        });
    }
    add(r, 3);
}

fn test(c: bool, r: &mut String) {
    if c {
        add(r, 1);
    } else {
        show(r);
    }
    show(r);
}

fn add(s: &mut String, n: i32) {}
fn show(s: &String) {}
