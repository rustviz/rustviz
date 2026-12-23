fn main() {
    let light = String::from("light");
    let dark = String::from("dark");
    let hour = 21;

    let mut theme = &light;
    if hour > 19 {
        theme = &dark;
    }
    println!("Using the {} theme", theme);

    let archived = light;
    println!("Archived: {}", archived);
    println!("Kept: {}", dark);
}
