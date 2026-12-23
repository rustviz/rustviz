fn carry(cells: Vec<Option<String>>) -> Vec<String> {
    let mut last = String::from("?");
    let mut filled = Vec::new();
    for cell in cells {
        if let Some(text) = cell {
            last = text;
        }
        filled.push(last.clone());
    }
    println!("last was {last}");
    filled
}
