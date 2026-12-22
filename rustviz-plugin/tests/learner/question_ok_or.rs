fn find(names: &[String], want: &str) -> Result<usize, String> {
    let spot = names.iter().position(|n| n == want);
    let index = spot.ok_or(format!("{want} not found"))?;
    println!("found at {index}");
    Ok(index)
}
fn main() {
    let names = vec![String::from("Al"), String::from("Bo")];
    match find(&names, "Bo") {
        Ok(i) => println!("{}", names[i]),
        Err(why) => println!("{why}"),
    }
}
