fn main() {
    let key = 'Y';
    let ready = true;

    if key == 'n' || key == 'N' {
        println!("Stopped.");
    } else if ready && (key == 'y' || key == 'Y') {
        println!("Started.");
    } else {
        println!("Try again.");
    }
}
