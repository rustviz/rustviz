// shape: option juggling: iter_mut().find returning Option<&mut i32>.
// Found by ver13b (probes/fresh/f12_iter_mut_find.rs).
fn first_even(v: &mut Vec<i32>) -> Option<&mut i32> {
    v.iter_mut().find(|x| **x % 2 == 0)
}
fn main() {
    let mut v = vec![1, 4, 6];
    if let Some(x) = first_even(&mut v) {
        *x = 0;
    }
    let found = first_even(&mut v).map(|x| {
        *x += 1;
        *x
    });
    println!("{:?} {:?}", v, found);
}
