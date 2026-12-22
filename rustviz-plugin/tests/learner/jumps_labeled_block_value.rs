fn main() {
    let stock = vec![("pen", 0), ("cup", 4)];
    let wanted = String::from("cup");
    let count = 'search: {
        for (name, count) in &stock {
            if *name == wanted {
                break 'search *count;
            }
        }
        println!("no {wanted}");
        0
    };
    let wanted = format!("{wanted}s");
    println!("{count} {wanted}");
}
