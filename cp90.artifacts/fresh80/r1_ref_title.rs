fn main() {
    let title = String::from("Dune");
    let shelf = &title;
    println!("On the shelf: {}", shelf);

    let length = title.len();
    println!("The title has {} letters", length);
    println!("Still on the shelf: {}", shelf);

    let sold = title;
    println!("Sold: {}", sold);
}
