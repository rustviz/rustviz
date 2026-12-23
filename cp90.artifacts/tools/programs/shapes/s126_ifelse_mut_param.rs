fn toggle(names: &mut Vec<String>, name: String) {
    if names.contains(&name) {
        names.retain(|other| *other != name);
        println!("removed {name}");
    } else {
        names.push(name);
    }
    println!("{} names", names.len());
}
