fn two_forks(mut v: Vec<String>, a: bool) {
    for x in &mut v {
        if a {
            x.push('1');
            break;
        }
        if x.is_empty() {
            x.push('2');
            break;
        }
        x.push('3');
    }
    drop(v);
}
