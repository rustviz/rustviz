fn basket(need: bool, item: String) {
    let mut list = vec![];
    if need {
        list.push(item);
    } else {
        println!("{item}");
    }
    println!("{list:?}");
}
