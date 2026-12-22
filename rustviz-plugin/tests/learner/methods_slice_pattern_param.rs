fn bump(values: &mut [i32]) {
    if let [first, ..] = values {
        *first += 1;
        *first += 2;
    }
}

fn main() {
    let mut nums = [1, 2, 3];
    bump(&mut nums);
    println!("{nums:?}");
}
