struct Thermostat {
    target: f64,
    current: f64,
}

impl Thermostat {
    fn is_cold(&self) -> bool {
        self.current < self.target
    }

    fn heat(&mut self) {
        while self.is_cold() {
            self.current += 0.5;
        }
    }
}

fn main() {
    let mut hall = Thermostat { target: 20.0, current: 17.5 };
    if hall.is_cold() {
        println!("Heating from {}", hall.current);
        hall.heat();
    }
    println!("The hall is at {}", hall.current);
}
