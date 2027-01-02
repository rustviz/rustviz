#![allow(unused)]

fn hold<'a>(x: &'a String, other: &'a String) -> &'a String {
    x
}

fn through(x: &mut i32) -> &mut i32 {
    x
}

fn some_books(mut a: String, mut b: String, ready: bool) {
    let entry = Some(&a);
    let yes = ready && entry.unwrap() > &b;
    a.clear();
    b.clear();
}

fn longer(s: String, t: String) -> bool {
    s.as_str() >= t.as_str()
}

fn current(s: String) -> bool {
    s.trim() == "present"
}

fn same_label(a: String, b: String) -> bool {
    a.trim_start() == b.trim_end()
}

fn before_reading(mut a: String, mut b: String, ready: bool) {
    let printed = if ready || a.trim() == b.as_str() {
        a.push('!');
        true
    } else {
        b.push('?');
        false
    };
}

fn next_to_each_other(mut a: String, mut b: String, mut c: String) {
    let same = hold(&a, &b) == &c;
    a.clear();
    b.clear();
    c.clear();
}

fn using_both(mut a: String, mut b: String) {
    let same = hold(&a, &b) == hold(&b, &a);
    a.clear();
    b.clear();
}

fn before_return(a: String, b: String, c: String) -> bool {
    hold(&a, &b) < hold(&c, &b)
}

fn changed(a: String, mut b: String) -> bool {
    let equal = a.as_str() == {
        b.push('!');
        b.as_str()
    };
    equal
}

fn still_reading(a: String, b: String, ready: bool) -> bool {
    let entry = Some(&a);
    ready && (entry.unwrap() != &b || a.trim() == "Book")
}

fn at_the_end(mut a: i32, mut b: i32) {
    let first = through(&mut a) < through(&mut b);
    a += 1;
    b += 1;
}

fn on_both_sides(a: &mut i32, b: &mut i32) {
    let same = through(a) == through(b);
    *a += 1;
    *b += 1;
}

fn printed(mut a: String, mut b: String) {
    println!("{}", a.trim() == b.trim());
    a.clear();
    b.clear();
}

fn in_a_list(a: String, b: String, flag: bool) -> Vec<bool> {
    vec![a.trim() > b.trim(), flag || a.trim() == "Book"]
}

fn in_a_call(a: String, b: String) {
    assert!(a.trim() != b.trim());
}

fn main() {
    printed(String::new(), String::new());
}
