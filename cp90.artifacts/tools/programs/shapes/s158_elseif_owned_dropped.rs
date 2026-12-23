fn store(data: Vec<u8>, mode: u32) -> usize {
    if mode == 0 {
        drop(data);
        return 0;
    } else if mode == 1 {
        println!("small mode");
    } else {
        println!("full mode");
    }
    println!("{data:?}");
    data.len()
}
