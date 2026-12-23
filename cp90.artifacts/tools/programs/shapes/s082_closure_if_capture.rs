fn main() {
    let limit = String::from("medium");
    let fits = |size: &str| {
        if size.len() > limit.len() {
            return false;
        }
        true
    };
    println!("{}", fits("small"));
    println!("{limit}");
}
