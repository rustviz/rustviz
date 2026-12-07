// #2025: a field reached through a reference to a Box, a reference to a
// reference, or a Box in a Box is written `b.x`: the auto-derefs are
// implicit. MIR's `(*(*b)).x` is not `*b.x`, which would dereference the
// field.
struct P { x: i32, s: String }
struct Node { val: i32, next: Option<Box<Node>> }

fn through_ref_box(b: &Box<P>) -> usize {
    let n = b.x;
    let l = &b.s;
    l.len() + n as usize
}

fn through_mut_box(n: &mut Box<Node>) -> i32 {
    n.val += 1;
    let r = &mut n.next;
    if r.is_some() { 1 } else { n.val }
}

fn main() {
    let p = P { x: 1, s: String::new() };
    let r = &p;
    let rr = &r;
    let x = rr.x;
    println!("{}", x);
    let bb = Box::new(Box::new(P { x: 1, s: String::new() }));
    let t = bb.x;
    let s = &bb.s;
    println!("{} {}", t, s);
    println!("{}", through_ref_box(&Box::new(P { x: 2, s: String::new() })));
    let mut n = Box::new(Node { val: 0, next: None });
    println!("{}", through_mut_box(&mut n));
}
