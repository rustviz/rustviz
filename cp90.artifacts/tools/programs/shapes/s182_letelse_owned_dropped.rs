fn start(engine: String, key: Option<u32>) -> u32 {
    let Some(number) = key else {
        drop(engine);
        println!("no key");
        return 0;
    };
    println!("{engine} starts with key {number}");
    drop(engine);
    number
}
