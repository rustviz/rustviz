fn keep_or<T>(value: Option<T>, fallback: T) -> T {
    match value {
        Some(inner) => inner,
        None => fallback,
    }
}

fn twice<T: Clone>(value: T) -> (T, T) {
    let copy = value.clone();
    (value, copy)
}

fn main() {
    let name = keep_or(None, String::from("guest"));
    let (left, right) = twice(name);
    println!("{} {}", left, right);
    let n = keep_or(Some(3), 0);
    println!("{}", n);
}
