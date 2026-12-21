// shape: slices: the &mut analogue of d3.
// Found by ver13b (probes/sib/d4_mid_mut_split.rs).
// f05 mid@L9, &mut analogue: the loan inner took on *mid lasts while l/r (split from *inner) are used
fn main() {
    let mut v = vec![1, 2, 3, 4, 5];
    let mid = &mut v[..];
    let inner = &mut mid[1..4];
    let (l, r) = inner.split_at_mut(1);
    l[0] += 1;
    r[0] += 1;
    mid[0] = 9;
    println!("{:?}", v);
}
