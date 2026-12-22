fn pick(words: &[String], index: usize) -> Result<&String, String> {
    words.get(index).ok_or(format!("no word at {index}"))
}

fn main() -> Result<(), String> {
    let line = String::from("open the door");
    let words: Vec<String> = line.split(' ').map(String::from).collect();
    let verb = pick(&words, 0)?;
    let object = pick(&words, 2)?;
    println!("{verb} -> {object}");
    let count = words.len();
    drop(words);
    if count > 5 {
        return Err(line);
    }
    println!("fine: {line}");
    Ok(())
}
