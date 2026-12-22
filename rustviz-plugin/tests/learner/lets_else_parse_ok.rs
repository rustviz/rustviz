fn main() {
    let fields = vec!["12", "x", "30"];
    let mut largest: Option<i32> = None;
    for field in &fields {
        let Some(value) = field.parse::<i32>().ok() else {
            continue;
        };
        if largest.is_none_or(|best| value > best) {
            largest = Some(value);
        }
    }
    println!("{largest:?} of {}", fields.len());
}
