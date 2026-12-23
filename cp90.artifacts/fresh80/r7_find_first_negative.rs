fn main() {
    let readings = vec![4, 7, -2, 9, -5];
    let mut position = None;

    for (index, reading) in readings.iter().enumerate() {
        if *reading < 0 {
            position = Some(index);
            break;
        }
    }

    match position {
        Some(index) => println!("First negative at {}", index),
        None => println!("All {} readings are fine", readings.len()),
    }
}
