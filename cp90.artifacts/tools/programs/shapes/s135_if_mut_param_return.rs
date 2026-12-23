fn add_guest(guests: &mut Vec<String>, name: &str) {
    if guests.len() >= 10 {
        println!("no room for {name}");
        return;
    }
    guests.push(name.to_string());
    println!("{} guests", guests.len());
}
