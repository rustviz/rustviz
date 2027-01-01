fn main() {
    let degrees = 4.0;
    let outside = true;
    let windy = false;

    if degrees <= 0.0 && outside {
        println!("Watch for ice.");
    } else if degrees < 10.0 && (outside || windy) {
        println!("Take a jacket.");
    } else {
        println!("A light sweater will do.");
    }
}
