fn f(values: Vec<i32>, later: Option<String>) {
    for n in values { drop(n); } if let Some(s) = later { drop(s); }
}
