fn spend(coins: &mut Vec<u32>) -> u32 {
    let mut spent = 0;
    loop {
        match coins.last() {
            Some(coin) => spent += coin,
            None => break,
        }
        coins.pop();
    }
    println!("spent {spent}");
    spent
}
