struct Car {
    owner: String,
    engine: Option<String>,
}

fn repair(engine: String) -> String {
    format!("repaired {}", engine)
}

fn main() {
    let mut car = Car {
        owner: String::from("Greta"),
        engine: Some(String::from("diesel engine")),
    };

    let engine = match car.engine.take() {
        Some(engine) => engine,
        None => {
            println!("{} has no engine", car.owner);
            return;
        }
    };

    let engine = repair(engine);
    car.engine = Some(engine);
    if let Some(engine) = &car.engine {
        println!("{} drives with a {}", car.owner, engine);
    }
}
