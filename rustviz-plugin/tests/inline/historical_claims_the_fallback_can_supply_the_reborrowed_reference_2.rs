fn f(o: Option<&mut String>) -> usize {
        let mut fallback = String::new();
        let selected = o.unwrap_or(&mut fallback);
        selected.len()
    }
