fn take(arr: [Option<String>; 2]) -> Option<String> {
    match arr {
        [Some(s), None] | [None, Some(s)] => Some(s),
        [Some(a), Some(_)] => Some(a),
        [None, None] => None,
    }
}
