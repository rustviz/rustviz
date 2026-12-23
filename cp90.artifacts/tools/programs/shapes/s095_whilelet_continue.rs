fn main() {
    let mut pending = vec![5, -2, 9];
    let mut total = 0;
    while let Some(amount) = pending.pop() {
        if amount < 0 {
            println!("refund {amount}");
            continue;
        }
        total += amount;
    }
    println!("{total} {}", pending.len());
}
