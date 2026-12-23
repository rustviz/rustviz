struct Plant {
    name: String,
    height: u32,
}

impl Plant {
    fn grow(&mut self, amount: u32) {
        self.height += amount;
    }
}

fn main() {
    let mut garden = vec![
        Plant { name: String::from("fern"), height: 10 },
        Plant { name: String::from("rose"), height: 25 },
    ];

    for week in 1..4 {
        for plant in garden.iter_mut() {
            plant.grow(week);
        }
    }

    for plant in garden {
        println!("{} is {} cm tall", plant.name, plant.height);
    }
}
