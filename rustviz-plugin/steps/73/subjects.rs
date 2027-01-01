#![allow(unused)]

fn id(n: usize) -> usize {
    n
}

fn both(r: &mut String) {
    let s = &*r;
    println!(
        "{} {}",
        r,
        id({
            let n = s.len();
            n
        })
    );
}

#[derive(Debug)]
struct Item {
    name: String,
    count: usize,
}

fn size(s: &String) -> usize {
    s.len()
}

fn several(r: &mut Item) {
    let s = &*r;
    let q = &r.name;
    println!(
        "{:?} {} {}",
        r,
        r.name,
        id({
            let n = size(q);
            n
        })
    );
    let count = s.count;
}
