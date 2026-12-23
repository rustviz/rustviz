fn main() {
    let readings = [3, 3, 5, 8, 8];
    let mut previous = None;
    let mut changes = Vec::new();
    for reading in readings {
        if previous == Some(reading) {
            continue;
        }
        changes.push(reading);
        previous = Some(reading);
    }
    println!("{changes:?}");
}
