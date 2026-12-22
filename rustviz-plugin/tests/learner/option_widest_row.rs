fn widest(rows: &[Vec<String>]) -> Option<&Vec<String>> {
    let mut widest = rows.first()?;
    for row in &rows[1..] {
        if row.len() > widest.len() {
            widest = row;
        }
    }
    Some(widest)
}

fn main() {
    let mut rows = vec![vec![String::from("a")], Vec::new()];
    rows[1].push(String::from("b"));
    rows[1].push(String::from("c"));
    if let Some(row) = widest(&rows) {
        println!("{row:?}");
    }
    let cell = rows[1].remove(0);
    println!("{cell} {:?} {:?}", rows, widest(&[]));
}
