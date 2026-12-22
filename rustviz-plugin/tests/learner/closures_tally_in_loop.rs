fn main() {
    let orders = [12, 40, 7];
    let mut total = 0;
    let mut largest = 0;
    let mut record = |amount: i32| {
        total += amount;
        if amount > largest {
            largest = amount;
        }
    };
    for order in orders {
        record(order);
    }
    println!("total {total}, largest {largest}");
}
