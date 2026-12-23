pub fn stable(rows: [Vec<&str>; 2], i: usize) {
        let a = rows[i][0];
        let b = rows[1][i];
        println!("{a} {b}");
    }
