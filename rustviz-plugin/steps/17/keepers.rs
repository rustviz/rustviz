#![allow(unused)]

fn picture(mut s: String) {
    let pen = &mut s;
    let view = &*pen;
    let copy = view;
    println!("{view} {copy}");
    pen.push_str(".");
    let size = s.len();
}

fn show(s: &String) {
    println!("{s}");
}

fn finish(mut s: String) {
    let pen = &mut s;
    let view: &String = pen;
    show(view);
    s.push_str("!");
}

fn smaller(mut x: i32) {
    let view: &i32 = &mut x;
    let copy = view;
    let y = x + 1;
}

fn two(mut text: String) {
    let pen = &mut text;
    let first = &*pen;
    let next = &*pen;
    show(first);
    show(next);
    let size = text.len();
}

fn held(mut v: Vec<usize>) {
    let r = &mut v;
    r.push({
        let n = r.len();
        n
    });
    let values = v;
}

fn weaker_input(mut text: String) {
    show(&mut text);
    let pen = &mut text;
    show(&mut *pen);
    pen.push_str("!");
}
