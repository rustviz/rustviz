struct Door {
    code: String,
    log: Vec<String>,
}

impl Door {
    fn open(&mut self, attempt: Option<String>) -> Result<(), String> {
        let attempt = attempt.ok_or(String::from("no code typed"))?;
        if attempt != self.code {
            self.log.push(attempt);
            return Err(String::from("wrong code"));
        }
        Ok(())
    }
}

fn main() {
    let mut door = Door { code: String::from("2580"), log: Vec::new() };
    let typed = Some(String::from("1234"));

    if let Err(message) = door.open(typed) {
        println!("Closed: {}", message);
    }
    println!("{} wrong attempts", door.log.len());
}
