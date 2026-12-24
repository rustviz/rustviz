pub fn short(value: String) -> usize {
    let item = Some(&value);
    let answer = item.unwrap().len();
    answer
}

pub fn tall(value: String) -> usize {
    let item = Some(&value);
    let answer = item
        .unwrap()
        .len();
    answer
}
