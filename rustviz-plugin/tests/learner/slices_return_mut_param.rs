fn squeeze(values: &mut [i32]) -> &[i32] {
    if values.is_empty() {
        return values;
    }
    let kept = 1;
    values[0] = kept;
    values
}

fn main() {
    println!("{:?}", squeeze(&mut [3, 1]));
}
