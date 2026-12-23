pub fn outer<'a>(rows: &'a Vec<&'a Vec<i32>>) -> &'a i32 {
                &rows[1][0]
            }
