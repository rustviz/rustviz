fn main() {
    let alice = String::from("Alice");
    let bob = String::from("Bob");

    let mut current = &alice;
    println!("{} starts", current);

    current = &bob;
    println!("Now it is {}'s turn", current);

    current = &alice;
    println!("Back to {}", current);

    println!("{} played against {}", alice, bob);
}
