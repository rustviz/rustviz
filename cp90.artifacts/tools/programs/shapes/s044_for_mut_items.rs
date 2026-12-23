fn raise(salaries: &mut Vec<u32>, limit: u32) {
    for salary in salaries.iter_mut() {
        if *salary > limit {
            continue;
        }
        *salary += 100;
    }
    println!("{salaries:?}");
}
