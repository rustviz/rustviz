pub fn f(mut a: String, mut b: String, picks: Vec<bool>) {
    let mut current;
    current = &mut a;
    for pick in picks {
        current.clear();
        if pick {
            current = &mut b;
            continue;
        }
        current = &mut a;
    }
    current.push('!');
}
