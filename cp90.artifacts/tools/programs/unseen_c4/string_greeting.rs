fn main() {
    let first = String::from("Hello");
    let second = String::from("world");

    let mut greeting = first + ", ";
    greeting += &second;
    greeting.push('!');
    println!("{}", greeting);

    let length = greeting.len();
    let loud = greeting.to_uppercase();
    println!("{} ({} bytes)", loud, length);
    println!("{} was only borrowed", second);
}
