fn main() {
    let password = String::from("s3cret!");
    let long = password.len() > 6;
    if long && password.contains('!') {
        println!("strong");
    }
    println!("{} letters", password.len());
}
