fn main() {
    let names = vec![String::from("Ida"), String::from("Paul"), String::from("Max")];
    let points = vec![31, 17, 25];

    let table: Vec<(String, i32)> = names.into_iter().zip(points).collect();
    let mut bonus = 0;

    let with_bonus: Vec<String> = table
        .iter()
        .map(|(name, score)| {
            bonus += 1;
            format!("{}: {}", name, score + bonus)
        })
        .collect();

    println!("{}", with_bonus.join("\n"));
    let total: i32 = table.iter().map(|(_, score)| score).sum();
    println!("Total without bonus: {}, last bonus: {}", total, bonus);
}
