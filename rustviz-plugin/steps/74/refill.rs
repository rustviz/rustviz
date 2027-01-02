#![allow(unused)]

struct Name {
    first: String,
    last: String,
}

struct Entry {
    name: Name,
    code: String,
}

fn first(mut e: Entry, next: Name) -> Entry {
    let old = e.name.first;
    e.name = next;
    e
}

fn last(mut e: Entry, next: String) -> Entry {
    let old = e.name;
    e.name = Name {
        first: next,
        last: String::new(),
    };
    let q = &e.name.last;
    e
}

fn separate(mut e: Entry, first: String, last: String) -> Entry {
    let a = e.name.first;
    let b = e.name.last;
    e.name.last = last;
    e.name.first = first;
    let full = &e.name;
    e
}

fn together(mut e: Entry, name: Name) -> Entry {
    let previous = e.name;
    e.name = name;
    println!("{}", e.name.first);
    e
}

fn overwrite(mut e: Entry, next: Entry) {
    let a = e.name.first;
    e = next;
}

fn siblings(mut e: Entry, name: Name) {
    let old = &e.name.last;
    let first = e.name.first;
    e.name = name;
    let last = e.name.last;
}

fn other_side(mut e: Entry, name: Name) {
    let old = &e.name;
    e.name.first = e.code;
    let now = &e.name;
    e.name = name;
}
