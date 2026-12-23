fn f(rows: &[Vec<String>]) {
    for row in rows {
        for cell in row {
            println!("{cell}");
        }
    }
}
