#![allow(unused)]
fn save(s: String) {}

fn before(full: bool, s: String) {
    if full {
        save(s);
    }
}

fn store(full: bool, s: String) {
    if full {
        save(s);
        return;
    }
    println!("{s}");
}

fn twice(a: bool, b: bool) {
    if a && b {}
    if a && b {}
}

fn either(a: bool, b: bool) {
    if a || b {}
}

fn after(full: bool, s: String) {
    if full {
        save(s);
    } else {
        println!("{s}");
    }
}
