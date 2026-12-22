fn largest(list: &[i32]) -> Option<&i32> {
    let mut best = list.first()?;
    for item in list {
        if item > best {
            best = item;
        }
    }
    Some(best)
}

fn main() {
    let mut numbers = vec![4, 8, 2];
    if let Some(top) = largest(&numbers[..2]) {
        println!("{top}");
    }
    numbers.push(10);
    let top = largest(&numbers);
    println!("{:?}", top);
}
