fn main() {
    let mut jobs = vec![(String::from("print"), 0), (String::from("scan"), 2)];
    while let Some((name, tries)) = jobs.pop() {
        if tries < 2 {
            println!("retry {name}");
            jobs.push((name, tries + 1));
            continue;
        }
        println!("finished {name}");
    }
    println!("{} jobs left", jobs.len());
}
