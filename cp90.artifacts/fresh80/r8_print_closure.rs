fn main() {
    let greeting = String::from("Good evening");
    let greet = |name: &str| println!("{}, {}!", greeting, name);

    greet("Marta");
    greet("Jonas");

    println!("The greeting was: {}", greeting);
    let farewell = greeting + " and goodbye";
    let letters = farewell.len();
    println!("{} ({} letters)", farewell, letters);
}
