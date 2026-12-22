fn main() {
    let names = vec![String::from("Ana"), String::from("Bo"), String::from("Cy")];
    let seats = vec![4, 7];
    let mut pairs = names.iter().zip(seats);
    let mut last = None;
    while let Some((name, seat)) = pairs.next() {
        println!("{name} sits at {seat}");
        last = Some(name);
    }
    if let Some(name) = last {
        println!("{name} was seated last");
    }
    let count = names.into_iter().count();
    println!("{count} names");
}
