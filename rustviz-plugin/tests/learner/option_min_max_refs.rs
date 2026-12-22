fn min_max(values: &[i32]) -> Option<(&i32, &i32)> {
    let mut iter = values.iter();
    let first = iter.next()?;
    let mut low = first;
    let mut high = first;
    for value in iter {
        if value < low {
            low = value;
        } else if value > high {
            high = value;
        }
    }
    Some((low, high))
}

fn main() {
    let temps = vec![21, 18, 30, 25];
    if let Some((low, high)) = min_max(&temps) {
        println!("from {low} to {high}");
    }
    println!("{} readings", temps.len());
}
