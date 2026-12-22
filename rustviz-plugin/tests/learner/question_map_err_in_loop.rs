fn total(words: &[&str]) -> Result<i32, String> {
    let mut sum = 0;
    for word in words {
        let n: i32 = word.parse().map_err(|_| format!("bad number {word}"))?;
        sum += n;
    }
    Ok(sum)
}

fn main() {
    println!("{:?}", total(&["1", "2"]));
    println!("{:?}", total(&["1", "x"]));
}
