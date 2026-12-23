fn run(flag: bool) -> usize {
    let left = String::from("a");
    let right = String::from("b");
    let select = || if flag { &left } else { &right };
    let result = select();
    result.len()
}
