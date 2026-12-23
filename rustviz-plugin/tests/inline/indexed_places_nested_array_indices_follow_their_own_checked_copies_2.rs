pub fn chosen(rows: [Vec<&str>; 2], i: usize, choose: fn() -> usize) {
        let a = rows[choose()][i];
        println!("{a}");
    }
