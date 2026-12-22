fn main() {
    let mut log = vec![String::from("start"), String::from("load"), String::from("stop")];
    let recent: Vec<&String> = log.iter().rev().take(2).collect();
    for entry in &recent {
        println!("{entry}");
    }
    let newest = recent[0].clone();
    log.push(newest);
    log.dedup();
    println!("{}", log.len());
}
