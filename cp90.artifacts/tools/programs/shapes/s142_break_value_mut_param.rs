fn next_free(used: &mut Vec<u32>) -> u32 {
    let mut number = 1;
    let free = loop {
        if !used.contains(&number) {
            used.push(number);
            break number;
        }
        number += 1;
    };
    println!("{} used", used.len());
    free
}
