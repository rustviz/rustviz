pub fn changed(rows: [Vec<&str>; 2], i: usize, mut j: usize) {
        j = j.wrapping_add(1);
        let left = rows[i][j];
        let right = rows[j][i];
        println!("{left} {right}");
    }
