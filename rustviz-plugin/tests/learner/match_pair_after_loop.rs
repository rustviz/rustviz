fn main() {
    let left: Option<String> = None;
    let right = Some(String::from("coin"));
    for round in 0..3 {
        println!("{round}");
    }
    match (left, right) {
        (Some(item), _) => println!("left has {item}"),
        (None, Some(item)) => println!("right has {item}"),
        (None, None) => println!("lost"),
    }
}
