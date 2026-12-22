struct Shoe {
    size: u32,
    style: String,
}

fn in_size(shoes: Vec<Shoe>, size: u32) -> Vec<Shoe> {
    shoes.into_iter().filter(|shoe| shoe.size == size).collect()
}

fn main() {
    let shoes = vec![
        Shoe { size: 10, style: String::from("sneaker") },
        Shoe { size: 13, style: String::from("sandal") },
    ];
    let mine = in_size(shoes, 10);
    let styles: Vec<&str> = mine.iter().map(|s| s.style.as_str()).collect();
    println!("{styles:?}");
    for shoe in mine {
        println!("{}", shoe.style);
    }
}
