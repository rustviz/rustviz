fn test_all(tool: String, rounds: u32) {
    'outer: loop {
        for part in 0..rounds {
            if part == 3 {
                drop(tool);
                break 'outer;
            }
            println!("{tool} tests part {part}");
        }
        println!("again");
    }
    println!("finished");
}
