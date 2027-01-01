#![allow(unused)]

enum Part { Here, There, Away }

fn where_to(p: Part, mut x: String) {
    let r = &x;
    match p {
        Part::Away => (),
        Part::Here => x.push_str("!"),
        Part::There => show(r),
    }
}

fn show(s: &String) {}
