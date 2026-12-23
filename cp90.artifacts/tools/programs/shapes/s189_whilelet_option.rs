fn countdown(start: u32) -> Vec<u32> {
    let mut current = Some(start);
    let mut seen = Vec::new();
    while let Some(number) = current {
        seen.push(number);
        current = number.checked_sub(1);
    }
    println!("{current:?}");
    seen
}
