// S1: each lifecycle clause comes from the MIR effects that reach its row,
// in order: a store versus a cleanup on one row, a move then a new value
// before the scope end, an arm that leaves before a `let` binds, a
// `continue`'s way out. Checked with rustc and a Drop-printing copy (the
// cx-rv3-s1 report's probes).

// `*b = (…)` drops what is left of the old payload and stores a new one
// on one row: the Copy field is overwritten, its column doesn't end.
fn replace_payload() {
    let mut b = Box::new((String::from("a"), 1));
    let s = b.0;
    *b = (String::from("c"), 3);
    println!("{} {} {}", s, b.0, b.1);
}

// A store into one element changes that element, not the whole array.
fn store_element() {
    let mut grid = [[0; 2]; 2];
    grid[1][0] = 7;
    println!("{:?}", grid);
}

// Moved on one path, then given a new value before the scope end: the
// scope end drops the value s holds then, on every path.
fn move_then_reinit(c: bool) {
    let mut s = String::from("a");
    if c {
        drop(s);
        s = String::from("b");
    }
    println!("{}", s);
}

// An arm that panics before the `let` binds s: on that path s doesn't
// exist yet, so it has no scope end there.
fn divergent_arm(n: u32) -> usize {
    let s = match n % 2 {
        0 => String::from("even"),
        1 => String::from("odd"),
        _ => unreachable!(),
    };
    s.len()
}

// `?` returning early leaves before x is bound.
fn early_return(a: &str) -> Result<i32, std::num::ParseIntError> {
    let x: i32 = a.parse()?;
    Ok(x + 1)
}

// A `continue` drops the arm's locals and o on its way out, on its own
// row: the arm's path doesn't reach the rows after it.
fn continue_exit(v: Vec<Option<String>>) -> usize {
    let mut n = 0;
    for o in v {
        if let Some(b) = o {
            n += b.len();
            continue;
        } else {
            n += 1;
        }
        n += 2;
    }
    n
}

// Bound, moved and ended on one row: the move, not the binding's state
// before the row, says why nothing is dropped at the end.
fn same_row() { let t = String::from("t"); drop(t); }

fn main() {
    replace_payload();
    store_element();
    move_then_reinit(true);
    println!("{}", divergent_arm(2));
    println!("{:?}", early_return("1"));
    println!("{}", continue_exit(vec![Some(String::from("x")), None]));
    same_row();
}
