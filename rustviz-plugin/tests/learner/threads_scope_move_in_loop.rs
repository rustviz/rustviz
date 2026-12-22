use std::thread;

fn main() {
    let mut cities = vec![String::from("Oslo"), String::from("Rome")];
    let greeting = String::from("hello");
    thread::scope(|s| {
        for (number, city) in cities.iter().enumerate() {
            let greeting = &greeting;
            s.spawn(move || println!("{number}: {greeting} {city}"));
        }
        println!("started {}", cities.len());
    });
    cities.push(greeting);
    println!("{cities:?}");
}
