fn pick(arr: [String; 2]) -> String {
    match arr {
        [a, b] if a.len() > b.len() => a,
        [_, b] => b,
    }
}
