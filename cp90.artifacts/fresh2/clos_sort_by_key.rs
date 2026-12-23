#[derive(Debug)]
struct City {
    name: String,
    population: u32,
}

fn main() {
    let mut cities = vec![
        City { name: String::from("Bergen"), population: 291 },
        City { name: String::from("Oslo"), population: 709 },
        City { name: String::from("Tromso"), population: 78 },
    ];

    cities.sort_by_key(|city| city.population);
    println!("Smallest: {:?}", cities[0]);

    cities.sort_by(|a, b| a.name.cmp(&b.name));
    let names: Vec<String> = cities.into_iter().map(|city| city.name).collect();
    println!("By name: {}", names.join(", "));
}
