fn merge(all: &mut Vec<String>, extra: Vec<String>) {
    for name in extra {
        if !all.contains(&name) {
            all.push(name);
        }
    }
    all.sort();
    println!("{} names", all.len());
}
