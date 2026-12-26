// Three rows, each with its own active field. A choice that persists
// through a gap needs the same side even where the two fields have
// no simultaneous forks on the same source row.
fn parts(turn: usize, t: (String, String, String)) {
    match turn {
        0 => drop(t.0),
        1 => drop(t.1),
        2 => drop(t.2),
        _ => {}
    }
}
