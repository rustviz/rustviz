fn note(mut notes: Vec<String>, mark: Option<u32>) -> Vec<String> {
    match mark {
        Some(number) if number > 9 => notes.clear(),
        Some(number) => notes.push(number.to_string()),
        None => {}
    }
    notes.push(String::from("done"));
    println!("{notes:?}");
    notes
}
