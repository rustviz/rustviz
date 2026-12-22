fn main() {
    let mut numbers = vec![3, 1, 3, 2, 1];
    let mut seen = Vec::new();
    numbers.retain(|n| {
        if seen.contains(n) {
            return false;
        }
        seen.push(*n);
        true
    });
    println!("{numbers:?}");
    seen.clear();
    println!("{}", numbers == seen);
}
