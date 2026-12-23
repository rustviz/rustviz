struct Cinema {
    seats: Vec<Vec<bool>>,
}

impl Cinema {
    fn reserve(&mut self, row: usize, seat: usize) -> bool {
        let line = &mut self.seats[row];
        if line[seat] {
            return false;
        }
        line[seat] = true;
        true
    }

    fn free_in_row(&self, row: usize) -> usize {
        self.seats[row].iter().filter(|taken| !**taken).count()
    }
}

fn main() {
    let mut cinema = Cinema { seats: vec![vec![false; 5]; 3] };
    let first = cinema.reserve(1, 2);
    let second = cinema.reserve(1, 2);
    println!("First try: {}, second try: {}", first, second);
    println!("{} seats left in row 1", cinema.free_in_row(1));
}
