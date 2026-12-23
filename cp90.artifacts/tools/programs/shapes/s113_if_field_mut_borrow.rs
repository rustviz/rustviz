struct Garden {
    plants: Vec<String>,
    water: u32,
}

fn tend(garden: &mut Garden) {
    let plants = &mut garden.plants;
    if plants.is_empty() {
        plants.push(String::from("rose"));
        garden.water += 1;
    }
    println!("{} plants", garden.plants.len());
}
