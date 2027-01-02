#![allow(unused)]

fn view<'a>(first: &'a String, second: &'a String) -> &'a String {
    first
}

fn compare<'a>(first: &'a str, second: &str) -> &'a str {
    first
}

fn same(a: String) {
    let t = (
        view(&a, &a)
    );
    compare(&a, &a);
}

fn two_names(a: String) {
    let p = &a;
    let q = &a;
    view(p, q);
}

fn one_name(a: String) {
    let p = &a;
    let q = &a;
    let t = view(p, q);
    view(t, p);
}

fn until_replaced(mut a: String, mut b: String) {
    let mut p = &mut a;
    let old = p.trim();
    p = (
        &mut b
    );
    println!("{old}");
    p.push('!');
}
