fn drop_zeros(values: &mut Vec<i32>) {
    let mut index = 0;
    while index < values.len() {
        if values[index] != 0 {
            index += 1;
            continue;
        }
        values.remove(index);
    }
}
