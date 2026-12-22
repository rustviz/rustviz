fn main() {
    let names = vec![String::from("Ann"), String::from("Bob")];
    let mut iter = names.iter();
    let first = iter.next();
    while let Some(name) = iter.next() {
        println!("then {name}");
    }
    println!("{:?}", first);
    let mut owned = names.into_iter();
    let ann = owned.next();
    println!("{:?} {}", ann, owned.len());
}
