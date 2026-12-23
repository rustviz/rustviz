fn main() {
    let mut tasks = vec!["wash", "dry", "fold"];
    while let Some(task) = tasks.pop() {
        println!("{task}");
    }
    tasks.push("rest");
    println!("{}", tasks.len());
}
