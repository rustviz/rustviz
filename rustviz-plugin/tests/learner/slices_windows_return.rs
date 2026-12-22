fn is_sorted(numbers: &[i32]) -> bool {
    for pair in numbers.windows(2) {
        if pair[0] > pair[1] {
            return false;
        }
    }
    true
}

fn main() {
    let numbers = vec![1, 2, 9];
    if is_sorted(&numbers) {
        drop(numbers);
        return;
    }
    println!("{numbers:?}");
}
