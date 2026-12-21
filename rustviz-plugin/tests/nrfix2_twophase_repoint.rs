// nrfix2 (#1717): a reference re-pointed while a two-phase borrow through
// it is only reserved. rustc accepts each call below: the arguments may
// read through the reference before re-pointing it (not write: E0499),
// may give it a new reference, and then use it freely; the call still
// gets the reference reserved before (it pushes onto the old referent).
// Borrowck kills the reserved loan at the re-point.
struct Holder<'a> {
    r: &'a mut Vec<usize>,
}

fn add(r: &mut Vec<usize>, n: usize) {
    r.push(n);
}

fn main() {
    let mut a = vec![1];
    let mut b = vec![2];
    let mut q = &mut a;
    q.push({ q = &mut b; q.len() });
    println!("{:?} {:?}", a, b);
    let mut c = vec![3];
    let mut d = vec![4];
    let mut p = &mut c;
    add(p, { p = &mut d; p.len() });
    println!("{:?} {:?}", c, d);
    let mut e = vec![5];
    let mut f = vec![6];
    let mut h = Holder { r: &mut e };
    h.r.push({ h.r = &mut f; h.r.len() });
    println!("{:?} {:?}", e, f);
    let mut g = vec![7];
    let mut k = vec![8];
    let mut m = &mut g;
    m.push({
        let n = m.len();
        m = &mut k;
        m.push(n);
        m.len()
    });
    println!("{:?} {:?}", g, k);
}
