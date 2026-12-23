// combo: recursive_enum + continue_kw + reinit_field: moving an enum inside a loop before continue is valid only if re-initialized on every continuing path
enum Chain {
    Link(String, Box<Chain>),
    End,
}

fn count_nonempty(mut cur: Chain) -> usize {
    let mut n = 0;
    loop {
        match cur {
            Chain::Link(s, rest) if s.is_empty() => {
                cur = *rest;
                continue;
            }
            Chain::Link(_s, rest) => {
                n += 1;
                cur = *rest;
            }
            Chain::End => break,
        }
    }
    n
}

fn main() {
    let c = Chain::Link(String::new(), Box::new(Chain::End));
    let _ = count_nonempty(c);
}
