fn main() {
    let rows = vec![Ok(String::from("7 apples")), Err(3), Ok(String::from("pears"))];
    for row in rows {
        let Ok(line) = row else {
            println!("bad row");
            continue;
        };
        let Some((count, fruit)) = line.split_once(' ') else {
            println!("no count in {line}");
            continue;
        };
        println!("{fruit}: {count}");
    }
}
