use super::*;

#[test]
fn holder_needs_provenance() {
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/shared_coerced_reborrow_939.rs"), |tcx, f| {
        if f.func != "let_coerced" {
            return;
        }
        let b = &crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local()).body;
        let mut a = access::accesses(b);
        let first = loc(1, 6);
        let next = loc(1, 7);
        let l = Local::from_usize(2);
        // _4 = &_2 and _3 = &(*(*_4)) share the &gx source span.
        let read = |a: &Accesses| {
            let used = Used(a, l);
            let Step::Continue(s) = used.step(Cut::At(first), None, Phase::Inside, &used.init()) else { panic!() };
            matches!(used.step(Cut::At(next), None, Phase::After, &s), Step::Yes)
        };
        assert!(!read(&a));
        a.get_mut(&next).unwrap().span = Some(b.source_info(loc(1, 2)).span);
        assert!(read(&a));
    });
}

#[test]
fn phrase_quantifiers() {
    use phrase::{phrase, Form::*};
    fixture("issue_1909_true_assignment", "run", |f, _| {
        let pred = Predicate::Borrow(fam1::P::LastUse);
        let mut d = point_at(f, loc(1, 4));
        let mut s = Support::new(f.cfgs[0].as_ref().unwrap(), &d);
        let yes = edge(1, 4, Otherwise);
        let no = edge(1, 4, Case(0));
        let name = |g| (g == yes).then(|| "On the If path".to_owned());
        assert_eq!(phrase(&s, &pred, name), Suppress);
        s.push(0, vec![yes], solver::YES);
        assert_eq!(phrase(&s, &pred, name), Universal);
        s.push(0, vec![no], solver::NO);
        assert_eq!(phrase(&s, &pred, name), Prefix(vec!["On the If path".into()]));
        assert_eq!(
            phrase(&s, &pred, |g| (g == no).then(|| "If move_first is false".into())),
            Complement(vec!["If move_first is false".into()])
        );
        assert_eq!(phrase(&s, &pred, |_| None), May);
        s.push(1, vec![], solver::YES | solver::NO);
        assert_eq!(phrase(&s, &pred, name), May);
        d.view = View::Borrowck;
        let mut checker = Support::new(f.cfgs[1].as_ref().unwrap(), &d);
        checker.push(0, vec![yes], solver::YES);
        assert_eq!(phrase(&checker, &pred, name), Suppress);
    });
}
