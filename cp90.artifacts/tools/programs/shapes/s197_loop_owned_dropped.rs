fn melt(ice: Vec<u32>) -> u32 {
    let mut minutes = 0;
    loop {
        minutes += 5;
        if minutes > 20 {
            drop(ice);
            break;
        }
        println!("{} cubes", ice.len());
    }
    println!("melted");
    minutes
}
