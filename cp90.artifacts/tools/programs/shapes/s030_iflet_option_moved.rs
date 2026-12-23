fn main() {
    let nickname = Some(String::from("Bo"));
    if let Some(name) = nickname {
        println!("hello {name}");
    } else {
        println!("hello stranger");
    }
    println!("done");
}
