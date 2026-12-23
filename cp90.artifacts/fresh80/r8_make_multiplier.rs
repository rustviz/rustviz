fn multiplier(factor: i32) -> impl Fn(i32) -> i32 {
    move |number| number * factor
}

fn apply<F: Fn(i32) -> i32>(values: &[i32], change: F) -> Vec<i32> {
    let mut changed = Vec::new();
    for value in values {
        changed.push(change(*value));
    }
    changed
}

fn main() {
    let triple = multiplier(3);
    let values = vec![1, 2, 5];

    let tripled = apply(&values, triple);
    let shifted = apply(&values, |number| number + 10);

    println!("{:?} {:?} {:?}", values, tripled, shifted);
}
