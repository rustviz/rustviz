// Fixed error[E0499]: cannot borrow `lamps[_]` as mutable more than once at a time
fn swap_brightness(lamps: &mut [u8], a: usize, b: usize) -> bool {
    let Ok([left, right]) = lamps.get_disjoint_mut([a, b]) else {
        return false;
    };
    let kept = *left;
    *left = *right;
    *right = kept;
    true
}

fn main() {
    let mut lamps = [10, 80, 30];
    println!("{}", swap_brightness(&mut lamps, 0, 1));
    println!("{}", swap_brightness(&mut lamps, 2, 2));
    println!("{lamps:?}");
}
