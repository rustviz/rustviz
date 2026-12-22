// Fixed error[E0716]: temporary value dropped while borrowed
fn main() {
    let line = String::from("  Red,Green,  Blue ");
    let lower = line.to_lowercase();
    let colours: Vec<&str> = lower.split(',').map(|part| part.trim()).collect();
    for colour in &colours {
        if colour.starts_with('g') {
            println!("found {colour}");
            break;
        }
    }
    println!("{} colours in {line:?}", colours.len());
}
