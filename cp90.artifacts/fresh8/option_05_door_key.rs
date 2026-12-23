struct Door {
    key: Option<String>,
}

impl Door {
    fn take_key(&mut self) -> Result<String, String> {
        match self.key.take() {
            Some(key) => Ok(key),
            None => Err(String::from("the key is already gone")),
        }
    }
}

fn main() {
    let mut door = Door {
        key: Some(String::from("brass key")),
    };

    for attempt in 1..=2 {
        match door.take_key() {
            Ok(key) => println!("attempt {}: got the {}", attempt, key),
            Err(message) => println!("attempt {}: {}", attempt, message),
        }
    }

    door.key = Some(String::from("spare key"));
    println!("key in the door: {:?}", door.key);
}
