// nfix1 (F2): a column shared by declarations that differ in `mut` names
// each one's mutability; one that agrees keeps the one word (all_mut).
pub fn shadow_match(msg: Option<String>, fallback: String) -> usize {
    let label = String::from("outer");
    let chosen = match msg {
        Some(msg) => {
            let label = msg;
            label
        }
        None => {
            let mut label = fallback;
            label.push('!');
            label
        }
    };
    chosen.len() + label.len()
}

pub fn unshadowed(c: bool, a: String, b: String) -> usize {
    if c {
        let mut x = a;
        x.push('!');
        x.len()
    } else {
        let x = b;
        x.len()
    }
}

pub fn three_arms(n: u8, a: String, b: String, d: String) -> usize {
    match n {
        0 => {
            let y = a;
            y.len()
        }
        1 => {
            let mut y = b;
            y.push('?');
            y.len()
        }
        _ => {
            let y = d;
            y.len()
        }
    }
}

pub fn all_mut(c: bool, a: String, b: String) -> usize {
    if c {
        let mut z = a;
        z.push('1');
        z.len()
    } else {
        let mut z = b;
        z.push('2');
        z.len()
    }
}
