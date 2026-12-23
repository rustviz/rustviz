pub fn nested(rows: Vec<Vec<String>>, mut i: usize, j: usize) {
        i = i.wrapping_add(1);
        println!("{}", rows[i][j].len());
        println!("{}", rows[j][i].len());
    }
