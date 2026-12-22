// Fixed error[E0502]: cannot borrow `planks` as mutable because it is also borrowed as immutable
fn main() {
    let mut planks = vec![4, 9, 3, 12];
    let count = planks.len();
    for i in 0..count {
        if planks[i] <= 5 {
            continue;
        }
        let half = planks[i] / 2;
        planks[i] -= half;
        planks.push(half);
    }
    println!("{count} became {}", planks.len());
    println!("{planks:?}");
}
