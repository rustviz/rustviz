struct Parking {
    car: Option<String>,
}

impl Parking {
    fn park(&mut self, car: String) -> Option<String> {
        self.car.replace(car)
    }

    fn leave(&mut self) -> Result<String, String> {
        match self.car.take() {
            Some(car) => Ok(car),
            None => Err(String::from("no car here")),
        }
    }
}

fn main() {
    let mut parking = Parking { car: None };
    parking.park(String::from("red van"));
    if let Some(towed) = parking.park(String::from("blue truck")) {
        println!("The {} was towed", towed);
    }

    for _ in 0..2 {
        match parking.leave() {
            Ok(car) => println!("The {} leaves", car),
            Err(e) => println!("Error: {}", e),
        }
    }
}
