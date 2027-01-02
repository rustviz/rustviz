#![allow(unused)]
fn keep(s: &mut String) -> &mut String {
    s
}
fn reading(p: &mut String, label: String) -> &mut String {
    let day = String::from("Mon");
    let title = keep(p);
    let end = String::new();
    title
}
fn reading_in_a_block(p: &mut String, label: String) -> &mut String {
    let day = String::from("Mon");
    let title = keep(p);
    {
        let next = keep(title);
        next
    }
}
fn shared(p: &mut String, label: String) -> &str {
    let day = String::from("Mon");
    let title = keep(p);
    let end = String::new();
    title.trim()
}
fn returned(p: &mut String, label: String) -> &mut String {
    let day = String::from("Mon");
    let title = keep(p);
    let end = String::new();
    return title;
}
fn explicit(p: &mut String, label: String) -> &mut String {
    let day = String::from("Mon");
    let title = keep(p);
    let end = String::new();
    &mut *title
}
fn consumed(p: &mut String, name: String) -> &mut String {
    let title = keep(p);
    drop(name);
    keep(title)
}

fn main() {
    let mut book = String::from("Leaves");
    let label = String::from("Library");
    let name = reading(&mut book, label);
    name.push('!');
    println!("{name}");
}

fn one_line(p: &mut String) -> &mut String { let name = &mut *p; name }

fn at_the_end(p: &mut String) -> &mut String {
    let name = {
        &mut *p
    };
    name
}

fn the_next_line(p: &mut String) -> &mut String {
    let name;
    name =
        &mut *p;
    name
}

fn two_borrows<'a>(p: &'a mut String, q: &'a mut String) -> &'a String {
    let first = &*p;
    let last = &*q;
    first
}
