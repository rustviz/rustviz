pub fn dynamic(rows: [[String; 1]; 2], choose: fn() -> usize) -> usize {
            rows[choose()].len() + rows[1].len()
        }
