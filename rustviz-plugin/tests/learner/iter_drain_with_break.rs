fn main() {
    let mut line = vec!["Ann", "Bob", "Cy", "Di"];
    let served: Vec<&str> = line.drain(..2).collect();
    println!("{:?}", served);
    line.push("Ed");
    for name in line.drain(..) {
        if name == "Di" {
            break;
        }
        println!("{name}");
    }
    println!("{}", line.len());
}
