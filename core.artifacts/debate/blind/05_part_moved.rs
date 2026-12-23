struct Person {
    name: String,
    age: u32,
}

fn show(p: Person, by_name: bool) {
    if by_name {
        let n = p.name;
        println!("{n}");
    }
    println!("{}", p.age);
}
