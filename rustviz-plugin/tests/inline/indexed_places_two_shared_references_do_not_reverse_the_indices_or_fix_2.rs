pub fn by_index<'a>(rows: &Vec<&'a Vec<i32>>, i: usize, j: usize) -> &'a i32 {
                &rows[i][j]
            }
