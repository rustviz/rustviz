fn label_all(numbers: &[i32]) -> Vec<String> {
    let mut labels = Vec::new();
    for number in numbers {
        let label;
        if *number == 0 {
            continue;
        }
        label = format!("no. {number}");
        println!("{label}");
        labels.push(label);
    }
    labels
}
