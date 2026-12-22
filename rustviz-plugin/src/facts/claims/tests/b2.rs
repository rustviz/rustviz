use super::*;
use MarkWitness::*;

#[test]
fn tail_void() {
    fixture("", "tail_void", |f, a| {
        // The first touch can unwind before the second read. After
        // that touch returns, only the arm avoiding the Void tail qualifies.
        mixed(&solve(f, &point_at(f, loc(0, 2)), &Used(a, Local::from_usize(3)), Budget::default()));
        expect(
            &solve(f, &after_call(f, loc(0, 3)), &Used(a, Local::from_usize(3)), Budget::default()),
            vec![vec![]],
            vec![],
        );
    });
}
#[test]
fn release_other_arrival() {
    let from = SegmentPoint::After(loc(1, 0));
    let header = loc(2, 0);
    let latch = loc(4, 0);
    let step = |a, b| route_step(from, &BTreeSet::new(), Cut::OnEdge(latch, header), true, a, Normal, b);
    assert!(step(header, loc(3, 0)));
    // The selected edge must still arrive live. Consumption occurs
    // on leaving the header, not before the observation.
    assert!(step(latch, header));
}

#[test]
fn false_arm() {
    compile(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/incoming_leg_through_later_join_1966.rs"),
        |tcx, f| {
            let m = review::model(tcx, f);
            assert_eq!(witness(&m, MarkRef::DotOutput(SiteId(111))).1, Edge(loc(0, 2), loc(2, 0)));
            let mark = MarkRef::Stroke { lane: LaneId(11), from: SiteId(111), to: SiteId(170) };
            let d = domain(f, &m, mark, View::Runtime, Window::Throughout);
            let leg = lanes(&m).nth(11).unwrap().spans[0].leg.clone();
            let piece = segment(&m, SiteId(116), SiteId(170), leg);
            assert!(matches!(stroke(&m,mark,View::Runtime,Some(&piece)),Some(DrawnSpan{from:Cut::Before(l),to,..})
            if l == loc(2,1) && to == [Cut::OnEdge(l,loc(5,0))]));
            expect(&solve(f, &d, &Hit(loc(3, 1), Phase::Inside), Budget::default()), vec![], vec![vec![edge(0, 2, Case(0))]]);
        },
    );
}
