//! B1. The only text authority is the final SVG. Until then carry
//! space-separated segment descriptors in the identity channel. Strip
//! these private descriptors even in contract mode, retaining ids only.
use super::{
    rv_attrs,
    statement::{seg_field, Seg},
    timeline_panel::single::SingleBody,
};
use crate::facts::{
    claims::{
        self,
        
    },
    
};
pub(crate) use claims::stated::Binding;
pub(crate) use borrow::Point;

mod binding;
mod borrow;

/// What each segment of a text says, one escaped entry each
/// (`rv_attrs::Identity::claims`).
pub(super) fn entries(segs: &[Seg]) -> Vec<String> {
    let mut add = vec![];
    for (i, s) in segs.iter().enumerate() {
        let mut ids = vec![];
        for t in s.tokens.iter().filter(|t| t.starts_with('@')) {
            if let Some(id) = t.strip_prefix("@lost:") {
                if id.starts_with("@point:") || id.starts_with("@binding:") {
                    continue;
                }
                let data = serde_json::to_string(&(i, [id], "", "")).unwrap();
                add.push(rv_attrs::escape(&seg_field(&data)));
            } else {
                ids.push(t);
            }
        }
        let data = serde_json::to_string(&(i, ids, &s.qualifier, &s.text)).unwrap();
        add.push(rv_attrs::escape(&seg_field(&data)));
    }
    add
}

#[cfg(test)]
mod tests {
    use super::super::{
        statement::{stmt_attr, Clause, PathQualifier, Statement},
        tooltip_merge::consolidate_tagged,
    };
    use super::*;

    fn tagged(id: &str) -> Statement {
        let mut s = Statement::plain("It ends.");
        s.clauses[0].tokens.0.push(id.to_owned());
        s
    }
    #[test]
    fn widening_is_per_clause() {
        let q = PathQualifier::arm("If", "If");
        let a = tagged("@4:1").with_qualifier(q);
        let b = tagged("@4:2");
        let (_, segs) = consolidate_tagged(vec![a, b]);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].tokens, ["@4:1", "@4:2"]);
        assert!(segs[0].qualifier.is_empty());
        assert!(stmt_attr(&segs).is_empty());
        let mut a = tagged("@4:1");
        a.clauses.push(Clause::new("More."));
        a.tokens.0.push("legacy".into());
        let (_, segs) = consolidate_tagged(vec![a, tagged("@4:2")]);
        assert!(segs[0].tokens.contains(&"@4:2".into()));
        assert_eq!(segs[1].tokens, ["legacy"]);
    }

}
