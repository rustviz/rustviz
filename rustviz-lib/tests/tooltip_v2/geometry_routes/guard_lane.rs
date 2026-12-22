//! A guard's reads run on the way into its own arm. An earlier arm
//! leads there by rustc's false edges only and never runs them.
use super::*;

fn read(d: &Document<'_>, row: usize) -> Pos {
    decision_point(d, &format!("key@L{row}:dot:duplicate"))
}

#[test]
fn guard_reads_after_a_plain_arm() {
    inspect_turn(
        "guard_reads_after_a_plain_arm",
        r#"struct Node {
    key: i32,
}
fn place(root: &mut Option<Node>, key: i32) -> i32 {
    match root {
        None => {
            *root = Some(Node { key });
            0
        }
        Some(node) if key == node.key => 1,
        Some(node) if key < node.key => key + 2,
        Some(_) => key + 3,
    }
}
fn main() {
    println!("{}", place(&mut None, 4));
}
"#,
        |d| {
            let none = read(d, 7).0;
            let (first, second, rest) = (read(d, 10).0, read(d, 11).0, read(d, 12).0);
            assert!(
                none + 10. < first && first + 10. < second && second + 10. < rest,
                "each guard reads key on its own arm: {none} {first} {second} {rest}"
            );
            for row in [10, 11] {
                let borrow = d
                    .descendants()
                    .filter_map(|n| n.attribute("data-rv-id"))
                    .find(|id| id.starts_with(&format!("root@L{row}:dot:mutable_lend")))
                    .unwrap();
                let lane = |id: &str| {
                    let mark = port_id(d, id).attribute("data-rv-mark").unwrap();
                    mark.split(';')
                        .find(|p| p.starts_with("g="))
                        .unwrap()
                        .to_owned()
                };
                assert_eq!(lane(&format!("key@L{row}:dot:duplicate")), lane(borrow));
            }
        },
    );
}

#[test]
fn guard_reads_on_the_first_arm() {
    inspect_turn(
        "guard_reads_on_the_first_arm",
        r#"fn place(root: Option<i32>, key: String) -> usize {
    match root {
        Some(n) if key.len() == n as usize => 1,
        Some(_) => key.len() + 2,
        None => 3,
    }
}
fn main() {
    println!("{}", place(None, String::new()));
}
"#,
        |d| {
            let at =
                |row| decision_point(d, &format!("key@L{row}:dot:static_lend+static_reacquire")).0;
            assert!(at(3) + 10. < at(4));
        },
    );
}
