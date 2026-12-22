struct Lot {
    slots: [Option<String>; 2],
}

impl Lot {
    fn park(&mut self, car: String) -> Result<usize, String> {
        for (number, slot) in self.slots.iter_mut().enumerate() {
            if slot.is_none() {
                *slot = Some(car);
                return Ok(number);
            }
        }
        Err(car)
    }
}

fn main() {
    let mut lot = Lot { slots: [None, None] };
    for plate in ["AA 1", "BB 2", "CC 3"] {
        match lot.park(plate.to_string()) {
            Ok(number) => println!("slot {number}"),
            Err(car) => println!("no room for {car}"),
        }
    }
    println!("{:?}", lot.slots);
}
