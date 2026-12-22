fn parse_all(words: &[&str]) -> Result<Vec<i32>, String> {
    words
        .iter()
        .map(|word| word.parse::<i32>().map_err(|e| format!("{word}: {e}")))
        .collect()
}

fn main() {
    let words = ["4", "eight", "15"];
    let parsed = parse_all(&words);
    let numbers = match parsed {
        Ok(numbers) => numbers,
        Err(message) => {
            println!("bad input, {message}");
            return;
        }
    };
    println!("{} numbers", numbers.len());
}
