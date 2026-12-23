fn f(b: Box<Box<[String;2]>>, c: bool) -> Option<String> {
    if c { let [x, _] = **b; Some(x) } else { None }
}
