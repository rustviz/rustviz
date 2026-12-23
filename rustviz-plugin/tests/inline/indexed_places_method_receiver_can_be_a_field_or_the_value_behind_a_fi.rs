pub fn fields(mut pair: Vec<(String, &mut String)>) {
        pair[1].0.push('c');
        pair[1].1.push('d');
    }
