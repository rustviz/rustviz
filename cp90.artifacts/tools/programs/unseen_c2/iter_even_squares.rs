fn main() {
    let numbers = vec![1, 2, 3, 4, 5, 6];

    let squares: Vec<i32> = numbers
        .iter()
        .filter(|n| *n % 2 == 0)
        .map(|n| n * n)
        .collect();
    println!("Squares of even numbers: {:?}", squares);

    let total: i32 = squares.iter().sum();
    println!("Their sum: {}", total);
    println!("From the list {:?}", numbers);
}
