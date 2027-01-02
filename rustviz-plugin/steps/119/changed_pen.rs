#![allow(unused)]

struct Pen {
    ink: String,
}

fn ink<'a>(mut pen: &'a Pen, other: &'a Pen) -> &'a String {
    pen = other;
    &pen.ink
}

fn keep(pen: &Pen) -> &Pen {
    pen
}

impl Pen {
    fn label<'a, 'b: 'a>(mut self: &'a Self, other: &'b Self) -> &'a str {
        self = keep(other);
        &self.ink
    }
}

fn back<'a>(mut pen: &'a Pen, other: &'a Pen) -> &'a String {
    let first = pen;
    pen = other;
    pen = first;
    &pen.ink
}

fn display(mut left: Pen, mut right: Pen) {
    let line = ink(&left, &right);
    println!("{line}");
    let old = left;
    let new = right;
}
