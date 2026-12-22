use std::collections::HashMap;
fn main() {
    let mut m = HashMap::from([(1, 10)]);
    let mut spare = 0;
    let hit = m.contains_key(&1);
    let r = if hit { m.get_mut(&1).unwrap() } else { &mut spare };
    println!("chosen");
    *r += 1;
    println!("{} {spare}", m.len());
}
