fn main() {
    let names = vec!["Ann", "Bob"];
    let place = names.iter().position(|n| n.len() == 3);
    let long = names.iter().map(|n| n.len()).max();
    println!("{place:?} {long:?}");
}
