fn main() {
    let mut v = vec![3, 1, 2];
    let sort = v.len() > 1;
    let part = match sort {
        true => v.as_mut_slice(),
        false => &mut [],
    };
    println!("sorting");
    part.sort();
    println!("{:?}", v);
}
