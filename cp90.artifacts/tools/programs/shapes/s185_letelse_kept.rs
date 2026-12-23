fn read_until_gap(cells: Vec<Option<u32>>) -> u32 {
    let mut last = 0;
    let mut sum = 0;
    for cell in cells {
        let Some(number) = cell else {
            println!("gap after {last}");
            break;
        };
        sum += number;
        last = number;
    }
    sum
}
