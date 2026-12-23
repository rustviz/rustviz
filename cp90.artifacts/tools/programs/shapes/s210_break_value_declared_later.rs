fn power(limit: u32) -> u32 {
    let answer;
    let mut value = 1;
    answer = loop {
        value *= 2;
        if value > limit {
            break value;
        }
    };
    println!("{answer} is above {limit}");
    answer
}
