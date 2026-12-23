fn first_gap(numbers: &[u32]) -> String {
    let text;
    let mut expected = 1;
    for number in numbers {
        if *number != expected {
            break;
        }
        expected += 1;
    }
    text = format!("{expected} is missing");
    println!("{text}");
    text
}
