struct Pet {
    food: u32,
    happy: bool,
}

fn feed(pet: &mut Pet, amount: u32) -> u32 {
    if pet.happy {
        return pet.food;
    }
    if amount > 3 {
        pet.happy = true;
    } else {
        pet.food += amount;
    }
    pet.food
}
