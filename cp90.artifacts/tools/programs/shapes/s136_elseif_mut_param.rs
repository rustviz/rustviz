fn adjust(speed: &mut i32, limit: i32) {
    if *speed > limit {
        *speed = limit;
    } else if *speed < 0 {
        *speed = 0;
    } else {
        *speed += 1;
    }
    println!("speed {speed}");
}
