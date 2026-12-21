// shape: two-phase: v.push(v.len()) and r.push(r.len()) through a &mut.
// Found by crtri (probes/src/p04_twophase.rs); class CR12.
fn main() {
    let mut v = vec![1, 2];
    v.push(v.len());
    let r = &mut v;
    r.push(r.len());
    println!("{:?}", v);
}
