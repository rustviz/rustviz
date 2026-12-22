fn bump(values: &mut Vec<i32>) -> &mut i32 {
    if values.is_empty() {
        values.push(0);
    }
    let first = &mut values[0];
    *first += 1;
    first
}

fn main() {
    let mut values = Vec::new();
    let first = bump(&mut values);
    *first *= 5;
    println!("{first}");
    values.push(2);
    println!("{:?}", values);
}
