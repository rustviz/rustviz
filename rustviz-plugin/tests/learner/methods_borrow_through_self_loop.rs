struct Garden {
    beds: Vec<String>,
    watered: usize,
}

impl Garden {
    fn water(&mut self) {
        let beds = &self.beds;
        for bed in beds {
            if bed.is_empty() {
                continue;
            }
            self.watered += 1;
        }
    }
}

fn main() {
    let mut garden = Garden { beds: vec![String::from("mint"), String::new()], watered: 0 };
    garden.water();
    println!("{}", garden.watered);
}
