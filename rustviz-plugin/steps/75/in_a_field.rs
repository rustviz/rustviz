#![allow(unused)]

struct Holder { value: i32 }
struct Number(i32);

fn id(i: i32) -> i32 { i }

fn named(c: bool) {
    let h = Holder { value: id(if c { 1 } else { 2 }) };
}

fn numbered(c: bool) {
    let k = Number(id(if c { 1 } else { 2 }));
}

fn pair(c: bool) {
    let k = (0, id(if c { 1 } else { 2 }));
}
