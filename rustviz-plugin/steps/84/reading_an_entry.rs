#![allow(unused)]

fn keep<'a>(title: &'a mut String, other: &'a String) -> &'a mut String {
    title
}
fn keep_both<'a>(title: &'a String, other: &'a String) -> &'a String {
    title
}

fn to_second_input(mut a: String, mut b: String) {
    let other = Some(&b);
    let title = keep(&mut a, other.unwrap());
    title.clear();
    b.clear();
}

fn after_a_choice(mut a: String, mut b: String, mut c: String, ready: bool) {
    let other = if ready { Some(&b) } else { Some(&c) };
    let title = keep(&mut a, other.unwrap());
    title.clear();
    b.clear();
    c.clear();
}

fn after_replacing(mut a: String, mut b: String, mut c: String) {
    let mut other = Some(&b);
    other = Some(&c);
    let title = keep(&mut a, other.unwrap());
    b.clear();
    title.clear();
    c.clear();
}

fn from_an_argument(mut a: String, mut b: String) {
    let title = keep(&mut a, Some(&b).unwrap());
    title.clear();
    b.clear();
}

fn after_a_pop(mut a: String, mut b: String, mut c: String) {
    let mut options = vec![&b, &c];
    let title = keep(&mut a, options.pop().unwrap());
    options.clear();
    title.clear();
    b.clear();
    c.clear();
}

fn read_both(mut a: String, mut b: String) {
    let title = keep_both(&a, Some(&b).unwrap());
    println!("{title}");
    a.clear();
    b.clear();
}

fn read_one(mut a: String, mut b: String) {
    let title = Some(&a).unwrap_or(&b);
    println!("{title}");
    a.clear();
    b.clear();
}

fn main() {
    read_one(String::new(), String::new());
}
