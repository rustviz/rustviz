#![allow(unused)]

fn page_number(c: bool) {
    let page: usize;
    if c && {
        page = 1;
        true
    } {
        // Can we insert a read here?
    }
}

fn missing_name(c: bool, mut name: String) {
    let borrowed = &name;
    if c && {
        name = String::new();
        true
    } {
        // The old address cannot be used here.
    }
}

fn read_on_one_side(c: bool, mut title: String) {
    let first = &title;
    if c && !first.is_empty() {
        // Is a mutable borrow of title possible?
    }
}
