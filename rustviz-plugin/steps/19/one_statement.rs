#![allow(unused)]

fn changed(mut x: i32) {
    let x = &mut x;
    *x += 1;
}

fn called(mut text: String) {
    let text = &mut text;
    text.push('!');
}

fn hidden(mut x: i32) {
    let mut r = &mut x;
    {
        let r = 5;
        x += r;
    }
}

fn shared(mut x: i32) {
    let mut r = &x;
    let r = 5;
    x += r;
}

fn incoming(mut r: &mut i32, mut y: i32) {
    let q = &mut *r; // Try r = &mut y; on the next line.
    *q += 1;
}

fn local(mut x: i32, mut y: i32) {
    let mut r = &mut x;
    let q = &mut *r; // Try r = &mut y; on the next line.
    *q += 1;
}

fn moved(mut r: &mut i32) {
    let q = r;
    *q += 1;
}

fn either(mut s: String) {
    let r = &mut s;
    r.push('b');
    // Try s.push('c') here. Then try r.push('d') instead.
    println!("{s}");
}
