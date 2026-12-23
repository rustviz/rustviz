fn main() {
    let temperatures = vec![18, 25, 31, 22, 29];
    let limit = 24;

    let warm: Vec<&i32> = temperatures
        .iter()
        .filter(|degrees| **degrees > limit)
        .collect();
    println!("Warm days: {:?}", warm);

    let labels: Vec<String> = temperatures
        .iter()
        .map(|degrees| format!("{}C", degrees))
        .collect();
    println!("{}", labels.join(" "));
}
