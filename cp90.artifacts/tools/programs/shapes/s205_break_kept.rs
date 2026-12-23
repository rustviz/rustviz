fn climb(heights: Vec<u32>) -> u32 {
    let mut top = 0;
    for height in heights {
        if height < top {
            println!("down again at {height}");
            break;
        }
        top = height;
    }
    println!("top {top}");
    top
}
