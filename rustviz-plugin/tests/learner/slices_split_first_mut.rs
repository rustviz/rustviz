fn add_to_rest(values: &mut [i32]) {
    if let Some((first, rest)) = values.split_first_mut() {
        for value in rest {
            *value += *first;
        }
        *first = 0;
    }
}

fn main() {
    let mut values = vec![3, 1, 2];
    add_to_rest(&mut values);
    add_to_rest(&mut values[1..]);
    println!("{:?}", values);
}
