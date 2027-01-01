#![allow(unused)]

struct Pair {
    a: i32,
    _a: i32,
}

fn pair(i: i32, j: i32) {
    let p = Pair { a: i, _a: j };
}

fn calculate(x: i32) {
    let p = (x+2,);
}

enum Entry {
    Name { r#type: String, _type: String },
}

fn name(_type: String, label: String) -> Entry {
    Entry::Name { _type, r#type: label }
}

fn nested(x: i32) {
    let p = Pair {
        _a: { (x + 2) * 3 },
        a: x,
    };
}

struct Tea {
    café: i32,
}

fn amount(n: i32) {
    let t = Tea { café: n };
}
