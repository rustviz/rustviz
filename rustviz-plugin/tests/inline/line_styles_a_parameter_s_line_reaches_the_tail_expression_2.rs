fn first(values: &mut Vec<i32>) -> &mut i32 {
    let first = &mut values[0];
    *first += 1;
    println!("-");
    &mut values[1]
}
