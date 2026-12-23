fn largest<T: PartialOrd + Copy>(items: &[T]) -> Option<T> {
    if items.is_empty() {
        return None;
    }
    let mut result = items[0];
    for &item in items {
        if item > result {
            result = item;
        }
    }
    Some(result)
}

fn main() {
    let ages = vec![31, 64, 27];
    let letters = ['k', 'z', 'c'];
    println!("oldest: {:?}", largest(&ages));
    println!("last letter: {:?}", largest(&letters));

    let empty: Vec<f64> = Vec::new();
    match largest(&empty) {
        Some(value) => println!("largest: {}", value),
        None => println!("nothing to compare"),
    }
}
