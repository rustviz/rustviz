// CR12 (crfix2): two-phase borrows. `v.push(v.len())` compiles: MIR takes
// `&mut v` for push first (a two-phase borrow, only reserved), then
// `&v` for len, and activates the mutable borrow at the call to push
// (borrowck's `TwoPhaseActivation`). While reserved, v may be read but
// not changed or moved: `v.push({ v.push(2); 3 })` is E0499 and
// `v.push({ let w = v; w.len() })` is E0505. The same holds through a
// reference: `r.push(r.len())` with `r: &mut Vec<usize>`.
// `u.push(1)` is the control: nothing uses u before the call starts, so
// it keeps the plain mutable-borrow wording.
fn main() {
    let mut v = vec![1, 2];
    v.push(v.len());
    let r = &mut v;
    r.push(r.len());
    println!("{:?}", v);
    let mut u = vec![1];
    u.push(1);
    println!("{:?}", u);
}
