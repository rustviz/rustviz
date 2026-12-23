fn nested(mut v: Vec<String>, rows: &[Vec<u8>]) {
    for row in rows {
        for x in &mut v {
            if row.len() > 2 {
                x.push('!');
                break;
            }
            x.push('?');
        }
        println!("{}", v.len());
    }
    drop(v);
}
