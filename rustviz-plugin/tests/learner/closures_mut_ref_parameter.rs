fn main() {
    let ending = String::from("!");
    let shout = |word: &mut String| {
        word.make_ascii_uppercase();
        word.push_str(&ending);
    };
    let mut first = String::from("stop");
    let mut second = String::from("go");
    shout(&mut first);
    shout(&mut second);
    drop(ending);
    println!("{first} {second}");
}
