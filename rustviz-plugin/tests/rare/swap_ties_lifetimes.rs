// The references trade targets, and rustc ties their lifetimes.
// "a is borrowed mutably by y." "b is borrowed mutably by x."
// Neither String is free between the two pushes.
fn main() {
    let mut a = String::new();
    let mut b = String::new();
    let mut x = &mut a;
    let mut y = &mut b;
    (x, y) = (y, x);
    x.push('x');
    y.push('y');
}
