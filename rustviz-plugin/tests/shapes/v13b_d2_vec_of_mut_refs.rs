// shape: option juggling: Vec<&mut i32> written through iter_mut() and `**r`.
// Found by ver13b (probes/sib/d2_vec_of_mut_refs.rs); class NC4.
fn main() {
    let mut a = 1;
    let mut b = 2;
    let mut refs: Vec<&mut i32> = vec![&mut a, &mut b];
    for r in refs.iter_mut() {
        **r += 10;
    }
    drop(refs);
    println!("{a} {b}");
}
