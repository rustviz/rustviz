struct Phone {
    owner: String,
    battery: Option<u8>,
}

fn use_phone(phone: &mut Phone) {
    if let Some(level) = &mut phone.battery {
        *level -= 1;
        println!("{level}% left");
        return;
    }
    println!("{} has no battery", phone.owner);
}
