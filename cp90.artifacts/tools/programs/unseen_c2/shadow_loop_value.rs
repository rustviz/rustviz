fn first_power_above(limit: u32) -> u32 {
    let mut power = 1;
    let result = loop {
        power *= 2;
        if power > limit {
            break power;
        }
    };
    result
}

fn main() {
    let limit = 100;
    let power = first_power_above(limit);
    println!("First power of two above {}: {}", limit, power);

    let limit = limit * 10;
    let power = first_power_above(limit);
    println!("First power of two above {}: {}", limit, power);
}
