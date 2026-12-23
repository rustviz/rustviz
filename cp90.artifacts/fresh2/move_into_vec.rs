fn main() {
    let first = String::from("alpha");
    let second = String::from("beta");
    let mut names = Vec::new();

    names.push(first);
    names.push(second.clone());

    println!("We still have {}", second);
    println!("The list has {:?}", names);

    let last = names.pop();
    if let Some(name) = last {
        println!("Took {} back out", name);
    }
    println!("{} name left", names.len());
}
