pub fn nested(rows: [[Vec<&str>; 2]; 2], i: usize, j: usize) {
        let a = rows[j][i][0];
        let b = rows[i][j][1];
        println!("{a} {b}");
    }
