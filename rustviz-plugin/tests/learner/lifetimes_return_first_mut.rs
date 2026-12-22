fn first(values: &mut Vec<i32>) -> &mut i32 {
    let first = &mut values[0];
    *first += 1;
    first
}

fn main() {
    let mut values = vec![1];
    *first(&mut values) += 1;
    println!("{values:?}");
}
