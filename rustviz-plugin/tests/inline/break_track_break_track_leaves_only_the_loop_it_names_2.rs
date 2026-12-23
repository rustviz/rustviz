fn labeled(mut v: Vec<String>, rows: &[Vec<u8>], stop: u8) {
    'outer: for row in rows {
        for n in row {
            if *n == stop {
                v.push(String::from("stop"));
                break 'outer;
            }
            v.push(String::from("go"));
        }
        v.clear();
    }
    drop(v);
}
