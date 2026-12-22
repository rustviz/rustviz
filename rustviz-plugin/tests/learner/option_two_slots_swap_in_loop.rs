fn main() {
    let mut left = Some(String::from("coin"));
    let mut right: Option<String> = None;
    for round in 0..3 {
        if left.is_some() {
            right = left.take();
        } else {
            left = right.take();
        }
        println!("round {round}");
    }
    match (left, right) {
        (Some(item), _) => println!("left has {item}"),
        (None, Some(item)) => println!("right has {item}"),
        (None, None) => println!("lost"),
    }
}
