fn main() {
    let mut words = vec![String::from("a"), String::from("b")];
    let pick = words.len();
    let w = match pick {
        2 => words[0].as_mut_str(),
        _ => words[1].as_mut_str(),
    };
    println!("picked");
    w.make_ascii_uppercase();
    println!("{:?}", words);
}
