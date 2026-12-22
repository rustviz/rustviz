fn main() {
    let mut best: Option<&mut i32> = None;
    let mut nums = vec![3, 8, 5];
    for n in nums.iter_mut() {
        if *n > 4 {
            best = Some(n);
        }
    }
    if let Some(b) = best {
        *b = 0;
    }
    println!("{:?}", nums);
}
