fn last_good(readings: &[Result<i32, String>]) -> i32 {
    let mut last = &0;
    for reading in readings {
        match reading {
            Ok(value) => last = value,
            Err(problem) => {
                println!("{problem}");
                continue;
            }
        }
        println!("so far {last}");
    }
    *last
}
