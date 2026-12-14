fn visible(flag: bool, s: &mut String) {
    let m = &mut *s;
    if flag {
        println!("{}", s);
        return;
    }
    m.push('a');
}

fn alias(other: bool, s: &mut String) {
    let m = &mut *s;
    let flag = other;
    if flag {
        println!("{}", s);
        return;
    }
    m.push('a');
}

fn inner(flag: bool, s: &mut String) {
    let m = &mut *s;
    let flag = flag;
    if flag {
        println!("{}", s);
        return;
    }
    m.push('a');
}

// The switch really tests the parameter, but the name at the dot
// denotes a different binding.
fn hidden(flag: bool, other: bool, s: &mut String) {
    let m;
    {
        let flag = other;
        m = &mut *s;
        let _ = flag;
    }
    if flag {
        println!("{}", s);
        return;
    }
    m.push('a');
}
