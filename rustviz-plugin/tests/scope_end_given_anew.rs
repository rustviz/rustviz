struct Seats {
    names: Vec<String>,
}

impl Seats {
    fn turn(&mut self, round: usize) -> &mut String {
        let seat = round % self.names.len();
        &mut self.names[seat]
    }
}

fn main() {
    let mut seats = Seats { names: vec![String::from("Ann"), String::from("Bo")] };
    seats.turn(3).push('!');
    println!("{:?}", seats.names);
}
