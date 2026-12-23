pub fn through(mut refs: Vec<&mut String>, i: usize) {
        refs[i].push('j');
        let one = &mut refs[0];
        one.push('k');
    }
