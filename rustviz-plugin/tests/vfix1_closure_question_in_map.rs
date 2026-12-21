fn main() {
    let words = vec![String::from("1 2"), String::from("3 x")];
    let parsed: Vec<Result<Vec<i32>, std::num::ParseIntError>> = words.iter().map(|w| {
        let mut nums = Vec::new();
        for part in w.split(' ') {
            nums.push(part.parse::<i32>()?);
        }
        Ok(nums)
    }).collect();
    println!("{:?}", parsed);
}
