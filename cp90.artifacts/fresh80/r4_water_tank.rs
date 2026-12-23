struct Tank {
    level: u32,
    capacity: u32,
}

impl Tank {
    fn free(&self) -> u32 {
        self.capacity - self.level
    }

    fn fill(&mut self, litres: u32) -> Result<u32, String> {
        if litres > self.free() {
            return Err(format!("only {} litres fit", self.free()));
        }
        self.level += litres;
        Ok(self.level)
    }
}

fn main() {
    let mut tank = Tank { level: 30, capacity: 100 };
    for litres in [50, 40] {
        match tank.fill(litres) {
            Ok(level) => println!("Level is now {}", level),
            Err(problem) => println!("Cannot fill: {}", problem),
        }
    }
    println!("Room left: {}", tank.free());
}
