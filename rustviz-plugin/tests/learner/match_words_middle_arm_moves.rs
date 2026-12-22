fn main() {
    let note = String::from("hi");
    let weather = "sunny";
    match weather {
        "storm" => println!("stay"),
        "rain" => drop(note),
        _ => println!("walk"),
    }
}
