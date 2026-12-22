fn main() {
    let mut letters = vec![String::from("a"), String::from("b"), String::from("c")];
    let mut taken = letters.drain(1..);
    let kept = taken.next();
    drop(taken);
    letters.push(String::from("z"));
    if let Some(letter) = kept {
        letters.push(letter);
    }
    println!("{:?}", letters);
}
