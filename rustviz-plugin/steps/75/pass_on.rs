#![allow(unused)]

fn view(s: &String) -> &String {
    s
}

fn show(s: &String) {}

fn another_input(a: String, b: String, first: bool) {
    let p = if first { &a } else { &b };
    show(view(p));
}

fn keep_it(a: String, b: String, first: bool) {
    let p = view(&a);
    let q;
    if first {
        q = p;
    } else {
        q = &b;
        show(p);
    }
    show(q);
}
