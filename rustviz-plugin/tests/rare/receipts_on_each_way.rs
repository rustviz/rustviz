#![allow(dead_code)]

struct Row<'s> {
    name: String,
    count: usize,
    tail: &'s str,
}

fn left() -> String { String::from("left") }
fn right() -> String { String::from("right") }
fn take(a: bool) -> Row<'static> {
    let row = Row {
        name: if a { left() } else { right() },
        count: 3,
        tail: "end",
    };
    let _ = (row.name.len(), row.count, row.tail);
    row
}
fn mixed(a: bool, other: String) -> String {
    let row = Row { name: if a { other } else { right() }, count: 5, tail: "ok" };
    row.name
}
fn choose<'s>(first: &'s str, second: &'s str) -> &'s str {
    if first.len() < second.len() { first } else { second }
}
fn lenders(a: bool) -> usize {
    let x = left();
    let y = right();
    let result = choose(&x, &y);
    let part = if a { x.as_str() } else { y.as_str() };
    part.len() + result.len()
}
fn literal(on: bool) -> usize {
    let x = left();
    let row = Row { name: right(), count: 0, tail: if on { "ok" } else { x.as_str() } };
    row.tail.len()
}
fn main() {}
