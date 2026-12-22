fn largest<T: PartialOrd + Copy>(list: &[T]) -> Option<T> {
    let mut best = *list.first()?;
    for &item in list {
        if item > best {
            best = item;
        }
    }
    Some(best)
}

fn main() {
    let ages = vec![31, 54, 18];
    let oldest = largest(&ages);
    let grades = ['b', 'a'];
    if let Some(grade) = largest(&grades) {
        println!("{:?} {}", oldest, grade);
    }
}
