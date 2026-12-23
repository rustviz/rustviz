//! Marks on one spot: a call's sign covers the dot under it, so the pointer
//! finds only one of them. Both say what is to be said there.
use super::claim::{print, Sentence, Text};
use super::Texts;

impl Texts {
    /// `spots`: a dot and a sign that lie on each other.
    pub(crate) fn share(&mut self, spots: &[(usize, usize)]) {
        for &(dot, sign) in spots {
            let both = together(&self.claims[dot], &self.claims[sign]);
            for n in [dot, sign] {
                self.of[n] = crate::expr_visitor_utils::display_text(&print(&both));
                self.claims[n] = both.clone();
            }
        }
    }
}

/// All of `dot`, and what only `sign` says at its place: behind the sentence
/// the sign has it after, before all where it comes first.
fn together(dot: &Text, sign: &Text) -> Text {
    let same = |a: &Sentence, b: &Sentence| serde_json::to_value(a).ok() == serde_json::to_value(b).ok();
    let mut both = dot.clone();
    let mut at = sign.iter().find_map(|s| both.iter().position(|d| same(d, s))).unwrap_or(both.len());
    for s in sign {
        match both.iter().position(|d| same(d, s)) {
            Some(n) => at = n + 1,
            None => { both.insert(at, s.clone()); at += 1; }
        }
    }
    both
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::claim::Claim;

    #[test]
    fn a_sign_and_its_dot_say_the_same() {
        let s = |line: usize| Sentence::from(Claim::OneSkips { from: line, to: line });
        let lines = |t: &Text| t.iter().map(|s| match s.claim { Claim::OneSkips { from, .. } => from, _ => 0 }).collect::<Vec<_>>();
        assert_eq!(lines(&together(&vec![s(1), s(3)], &vec![s(1), s(2)])), [1, 2, 3]);
        assert_eq!(lines(&together(&vec![s(2)], &vec![s(1), s(2)])), [1, 2]);
        assert_eq!(lines(&together(&vec![s(1)], &vec![s(2)])), [1, 2]);
        assert_eq!(lines(&together(&vec![], &vec![s(2)])), [2]);
    }
}
