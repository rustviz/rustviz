fn halve(number: &mut u32, steps: &mut Vec<u32>) {
    loop {
        if *number <= 1 {
            break;
        }
        *number /= 2;
        steps.push(*number);
    }
    steps.reverse();
    println!("{steps:?}");
}
