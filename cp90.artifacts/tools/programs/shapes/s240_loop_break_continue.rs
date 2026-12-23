fn odd_numbers(limit: u32) -> Vec<u32> {
    let mut number = 0;
    let mut odd = Vec::new();
    loop {
        number += 1;
        if number > limit {
            break;
        }
        if number % 2 == 0 {
            continue;
        }
        odd.push(number);
    }
    odd
}
