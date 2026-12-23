fn save(name: String) {
    println!("saved {name}");
}

fn submit(name: String, ready: bool) {
    if ready {
        save(name);
        return;
    }
    println!("{name} is not ready");
}
