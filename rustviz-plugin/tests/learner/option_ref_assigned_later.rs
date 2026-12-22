fn main() {
    let words = vec![String::from("a")];
    let mut found = None;
    println!("{found:?}");
    found = Some(&words[0]);
    println!("{found:?}");
    drop(words);
    println!("done");
}
