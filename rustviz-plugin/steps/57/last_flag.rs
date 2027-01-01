#![allow(unused)]

struct Flag {
    active: bool,
    r#type: bool,
}

fn kind<'a>(a: &Flag, b: &Flag, r#final: &'a Flag) -> &'a bool {
    &((r#final)
        .r#type)
}

fn check(a: Flag, b: Flag, c: Flag) {
    let value = kind(&a, &b, &c);
    let first = a;
    let second = b;
    let last = value;
    let third = c;
}
