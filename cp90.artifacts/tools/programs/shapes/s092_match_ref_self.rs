enum Size {
    Metres(f64),
    Feet(f64),
}

fn is_tall(size: &Size, name: &str) -> bool {
    let metres = match size {
        Size::Metres(value) => *value,
        Size::Feet(value) => value * 0.3,
    };
    if metres > 2.0 {
        println!("{name} is tall");
        return true;
    }
    false
}
