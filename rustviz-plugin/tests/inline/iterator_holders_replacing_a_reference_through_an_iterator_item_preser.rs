fn replace(mut first: String, second: String) {
    let mut refs = vec![&first];
    let slot = refs.iter_mut().next().unwrap();
    *slot = &second;
    println!("{:?}", refs);
    first.push('!');
}
