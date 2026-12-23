fn total(cells: Vec<Option<String>>) -> usize {
    let mut letters = 0;
    for cell in cells {
        if cell.is_none() {
            println!("empty cell");
            continue;
        }
        let text = cell.unwrap_or_default();
        letters += text.len();
    }
    letters
}
