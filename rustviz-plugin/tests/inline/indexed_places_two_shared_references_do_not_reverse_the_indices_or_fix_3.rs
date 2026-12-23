pub fn changed<'a>(rows: &Vec<&'a Vec<i32>>, mut i: usize) -> &'a i32 {
            i += 1;
            &rows[i][1]
        }
