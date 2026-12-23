fn main() {
    let fruits = vec![
        String::from("apple"),
        String::from("kiwi"),
        String::from("plum"),
    ];

    for i in 0..fruits.len() {
        println!("{}: {}", i + 1, fruits[i]);
    }

    for fruit in &fruits {
        println!("{} has {} letters", fruit, fruit.len());
    }

    let mut basket = Vec::new();
    for fruit in fruits {
        if fruit.len() == 4 {
            basket.push(fruit);
        }
    }
    println!("basket: {:?}", basket);
}
