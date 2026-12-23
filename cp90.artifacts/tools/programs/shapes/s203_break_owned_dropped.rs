fn unload(crates: Vec<String>) {
    let mut count = 0;
    for item in crates {
        if item == "stop" {
            drop(item);
            break;
        }
        println!("unloading {item}");
        count += 1;
    }
    println!("{count} unloaded");
}
