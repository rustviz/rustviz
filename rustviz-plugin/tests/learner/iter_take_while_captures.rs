fn main() {
    let costs = [4, 9, 2, 30];
    let mut budget = 20;
    let bought: Vec<&i32> = costs
        .iter()
        .take_while(|cost| {
            budget -= **cost;
            budget >= 0
        })
        .collect();
    println!("{} items", bought.len());
    if budget < 0 {
        println!("over by {}", -budget);
    }
    println!("{costs:?}");
}
