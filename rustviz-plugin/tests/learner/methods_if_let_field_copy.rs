struct Timer {
    limit: Option<u32>,
    ticks: u32,
}

impl Timer {
    fn tick(&mut self) -> bool {
        self.ticks += 1;
        if let Some(limit) = self.limit {
            return self.ticks >= limit;
        }
        false
    }
}

fn main() {
    let mut timer = Timer { limit: Some(2), ticks: 0 };
    while !timer.tick() {
        println!("{}", timer.ticks);
    }
}
