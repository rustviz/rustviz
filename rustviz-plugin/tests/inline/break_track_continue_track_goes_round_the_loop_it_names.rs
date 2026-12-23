fn rows(mut v: Vec<String>, rows: &[Vec<u8>]) {
    'rows: for row in rows {
        for n in row {
            if *n == 0 {
                v.push(String::from("zero"));
                continue 'rows;
            }
            println!("{}", n);
        }
        println!("row done");
    }
    println!("{}", v.len());
}
