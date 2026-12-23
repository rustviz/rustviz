pub fn changed_key<'a>(rows: &Vec<&'a Vec<i32>>, mut i: usize) -> &'a i32 {
            i += 1;
            &rows[0][i]
        }
