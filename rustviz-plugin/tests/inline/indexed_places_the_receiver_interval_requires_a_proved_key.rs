pub fn changed(mut refs: Vec<&mut String>, mut i: usize, choose: fn() -> usize) {
        refs[1].push('g');
        i = 0;
        refs[i].push('h');
        refs[choose()].push('i');
    }
