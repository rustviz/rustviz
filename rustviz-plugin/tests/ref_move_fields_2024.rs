// #2024: moving a reference moves only the reference. The fields of the
// data it points to stay where they are: they don't "travel with the moved
// value" (n: &mut P out of `as_mut()`, r2 = r). Moving a Box does take the
// Box's contents along (b2 = b), and that clause stays.
struct P { x: i32, s: String }

fn bump(o: &mut Option<Box<P>>) {
    match o.as_mut() {
        Some(n) => { n.x += 1; n.s.push('a'); }
        None => {}
    }
}

fn main() {
    let mut p = P { x: 1, s: String::new() };
    let r = &mut p;
    let r2 = r;
    r2.x += 1;
    r2.s.push('a');
    println!("{}", p.x);
    let b = Box::new(P { x: 1, s: String::new() });
    let b2 = b;
    println!("{} {}", b2.x, b2.s);
    let mut o = Some(Box::new(P { x: 2, s: String::new() }));
    bump(&mut o);
}
