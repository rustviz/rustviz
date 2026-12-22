fn main() {
    let mut names = [String::from("Zoe"), String::from("Abe"), String::from("Mo")];
    names.sort();
    let shortest = names.iter().min_by_key(|name| name.len());
    if let Some(name) = shortest {
        println!("shortest: {name}");
    }
    let [first, .., last] = &mut names;
    std::mem::swap(first, last);
    first.push('!');
    let [a, b, c] = names;
    println!("{a} {b}");
    drop(c);
}
