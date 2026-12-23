struct Theater {
    rows: Vec<Vec<bool>>,
}

impl Theater {
    fn reserve(&mut self) -> Result<(usize, usize), String> {
        for (r, row) in self.rows.iter_mut().enumerate() {
            for (s, taken) in row.iter_mut().enumerate() {
                if !*taken {
                    *taken = true;
                    return Ok((r, s));
                }
            }
        }
        Err(String::from("sold out"))
    }
}

fn main() {
    let mut theater = Theater { rows: vec![vec![true, true], vec![true, false]] };
    for _ in 0..2 {
        match theater.reserve() {
            Ok((row, seat)) => println!("Row {}, seat {}", row, seat),
            Err(message) => println!("Sorry, {}", message),
        }
    }
}
