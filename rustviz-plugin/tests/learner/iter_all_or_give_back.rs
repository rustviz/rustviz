struct Crate {
    label: String,
    weight: u32,
}

fn load(crates: Vec<Crate>, limit: u32) -> Result<u32, Vec<Crate>> {
    if !crates.iter().all(|c| c.weight <= limit) {
        return Err(crates);
    }
    Ok(crates.iter().map(|c| c.weight).sum())
}

fn main() {
    let crates = vec![
        Crate { label: String::from("books"), weight: 30 },
        Crate { label: String::from("piano"), weight: 300 },
    ];
    match load(crates, 100) {
        Ok(total) => println!("loaded {total}"),
        Err(crates) => println!("too heavy, starting with {}", crates[0].label),
    }
}
