fn squeeze(values: &mut [i32]) -> &[i32] {
    if values.is_empty() {
        return values;
    }
    let mut kept = 1;
    for i in 1..values.len() {
        if values[i] != values[kept - 1] {
            values[kept] = values[i];
            kept += 1;
        }
    }
    &values[..kept]
}

fn main() {
    let mut values = [1, 1, 2, 2, 2, 3];
    let short = squeeze(&mut values);
    println!("{short:?}");
    values[0] = 7;
    println!("{values:?}");
}
