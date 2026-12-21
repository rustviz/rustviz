// shape: smart pointers: deref coercion &mut Vec to &mut [T] in a call.
// Found by ver13 (probes/shapes/s15_deref_coercion_slice_mut.rs).
fn double(xs: &mut [i32]) {
    for x in xs {
        *x *= 2;
    }
}

fn sum(xs: &[i32]) -> i32 {
    xs.iter().sum()
}

fn main() {
    let mut v = vec![1, 2, 3];
    double(&mut v);
    let t = sum(&v);
    println!("{t} {:?}", v);
}
