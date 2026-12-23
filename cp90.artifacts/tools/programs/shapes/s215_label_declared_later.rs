fn find_pair(numbers: &[i32]) -> String {
    let text;
    'first: {
        for number in numbers {
            if *number == 7 {
                text = String::from("there is a seven");
                break 'first;
            }
        }
        text = String::from("no seven");
    }
    println!("{text}");
    text
}
