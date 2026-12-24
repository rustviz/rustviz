// The references trade targets, and rustc ties their lifetimes.
// A later use of either binding keeps both loans in force.
// Neither String is free between the two pushes.
fn main() {
    let mut a = String::new();
    let mut b = String::new();
    let mut x = &mut a;
    let mut y = &mut b;
    std::mem::swap(&mut x, &mut y);
    x.push('x');
    y.push('y');
}
