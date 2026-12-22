fn edit(kind: u8) {
    let mut scores = vec![1, 2];
    let it = scores.iter();
    println!("{}", it.len());
    match kind {
        0 => scores.push(3),
        1 => println!("one"),
        _ => println!("many"),
    }
    println!("{}", scores.len());
}
