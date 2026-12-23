fn f(o: Option<&mut String>) -> usize {
    o.unwrap_or(&mut String::new()).len()
}
