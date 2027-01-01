#![allow(unused)]

struct Point {
    x: i32,
    y: i32,
}

struct Plot {
    origin: Point,
    end: Point,
}

fn distance(plot: Plot) -> i32 {
    plot.end.x - plot.origin.x
}

fn offset(plot: &mut Plot) {
    (*plot).origin.x += plot.end.y;
    plot.origin.y = plot.end.x;
}

fn swap(a: &mut i32, b: &mut i32) {
    let t = *a;
    *a = *b;
    *b = t;
}

fn reflect(plot: &mut Plot) {
    swap(&mut plot.origin.x, &mut plot.end.x);
}

fn first(p: &Point) -> i32 {
    p.x
}

fn compare(mut plot: Plot) {
    let q = &mut plot.origin.x;
    let n = first(&plot.end);
    *q = n;
    let a = &plot.origin;
    let b = &plot.end.y;
    plot.origin.y += 1;
    let z = *b;
}
