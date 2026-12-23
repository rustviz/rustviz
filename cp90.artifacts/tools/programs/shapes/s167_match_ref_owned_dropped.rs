fn load(source: &Option<String>, buffer: Vec<u8>) -> usize {
    match source {
        None => {
            drop(buffer);
            println!("nothing to load");
            return 0;
        }
        Some(path) => println!("loading {path}"),
    }
    println!("{} bytes", buffer.len());
    buffer.len()
}
