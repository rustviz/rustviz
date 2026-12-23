fn sample(s: &mut [String]) -> &mut String {
    let r = s.iter_mut().nth(1).unwrap();
    r
}
