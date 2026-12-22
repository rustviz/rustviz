fn main() {
    let people = vec![("Ann", 20), ("Bob", 9), ("Cy", 41)];
    let (adults, kids): (Vec<_>, Vec<_>) = people.into_iter().partition(|p| p.1 >= 18);
    let oldest = adults.iter().map(|p| p.1).max();
    if kids.is_empty() {
        println!("adults only");
        return;
    }
    println!("{:?} {}", oldest, kids[0].0);
}
