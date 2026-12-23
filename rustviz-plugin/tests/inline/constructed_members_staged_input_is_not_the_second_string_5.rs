fn pairs(rows: Vec<(Option<String>, Option<String>)>) { drop(rows); }
fn f() {
    pairs(vec![(Some(String::from("pear")), None)]);
    let rows = vec![vec![String::from("red")], vec![String::from("blue")]];
    drop(rows);
}
