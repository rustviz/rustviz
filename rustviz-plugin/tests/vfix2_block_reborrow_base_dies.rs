// NC3 sibling outside a loop: r = &mut q.x, then q goes out of scope at L13; r
// still holds its reference into p.x and writes through it at L14.
struct Point {
    x: i32,
    y: i32,
}

fn bump(p: &mut Point) {
    let r;
    {
        let q = &mut *p;
        r = &mut q.x;
    }
    *r += 1;
    println!("{}", p.y);
}

fn main() {
    let mut p = Point { x: 1, y: 2 };
    bump(&mut p);
    println!("{}", p.x);
}
