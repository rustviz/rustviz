//! Fold the source graph onto one column per parameter. Entry and
//! Again are table rows, never different insertion permissions.
use super::{model::*, *};
use crate::steps::loops::{
    self, Arrival, Boundary, Failure, Holding, Operation, Origin, Point, Step,
};
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum Beat {
    Argument(usize),
    Arrivals,
    Read,
    Test,
    Action(usize),
    Back,
    After,
    Close(usize),
}

pub(super) struct Row {
    pub header: Holding,
    pub actions: Vec<Step>,
    pub close: Option<Origin>,
}

pub(super) struct Question {
    pub at: Point,
    pub read: [bool; 2],
    pub exclusive: [bool; 2],
    pub take: bool,
    pub assign: [bool; 2],
    pub arrivals: usize,
    pub losses: Vec<Origin>,
    pub witness: Option<Failure>,
}

pub(super) struct Chart {
    pub syntax: loops::Syntax,
    pub declarations: [Site; 2],
    pub beats: BTreeMap<Beat, (usize, usize)>,
    pub arrivals: [Row; 2],
    pub questions: BTreeMap<Point, Question>,
    pub gaps: Vec<(usize, usize, Point)>,
    pub table: [usize; 3],
}

impl Chart {
    pub fn width(&self) -> usize {
        112 + self.table.iter().sum::<usize>()
    }
}

pub(super) fn describe(
    file: &File,
    owner: u32,
    heading: Site,
    f: &Function,
    h: &loops::History,
) -> Body {
    use Beat::*;
    let syntax = f.iteration.as_ref().unwrap().clone();
    let mut tokens = vec![];
    let mut calls = BTreeMap::new();
    let mut columns = vec![];
    let mut beats = BTreeMap::new();
    let mut count = BTreeMap::<usize, usize>::new();
    let mut put = |beat, row| {
        let track = count.entry(row).or_default();
        beats.insert(beat, (row, *track));
        *track += 1;
    };
    for (i, b) in f.bindings.iter().enumerate() {
        tokens.push((b.token, Port::Column(i)));
        put(Argument(i), b.token.first);
        columns.push(Column {
            label: b.label.clone(),
            heading: vec![],
            invalid: None,
            hidden: vec![],
        });
    }
    tokens.push((syntax.test, Port::Column(0)));
    for beat in [Arrivals, Read, Test] {
        put(beat, syntax.test.first);
    }
    for (i, a) in syntax.actions.iter().enumerate() {
        let path = a.helper.start;
        tokens.push((a.variable, Port::Column(1)));
        tokens.push((a.helper, Port::Function(path)));
        calls.insert(path, (describe::path(file, a.helper), a.helper));
        let row = match a.kind {
            Operation::Take => a.variable.first,
            Operation::Replace => a.helper.first,
        };
        put(Action(i), row);
    }
    put(Back, syntax.body.last);
    put(After, syntax.body.last);
    put(Close(1), syntax.outer.last);
    put(Close(0), syntax.outer.last);
    let arrivals = [Arrival::Entry, Arrival::Again].map(|arrival| {
        let port = |point| {
            h.ports
                .iter()
                .find(|p| p.here.at == point && p.here.arrival == arrival)
                .unwrap()
        };
        let header = port(Point::Test).here.value;
        let actions = (0..syntax.actions.len())
            .map(|i| port(Point::Body(i)).outgoing[0].step.clone())
            .collect();
        let Step::Close { drop, .. } = port(Point::After).outgoing[0].step else {
            unreachable!()
        };
        Row {
            header,
            actions,
            close: drop,
        }
    });
    let questions = h
        .questions
        .iter()
        .map(|q| {
            let slots = &q.cases[0].slots;
            let answer = Question {
                at: q.at,
                read: slots.each_ref().map(|a| a.read),
                exclusive: slots.each_ref().map(|a| a.exclusive),
                take: slots[1].take.unwrap(),
                assign: slots.each_ref().map(|a| a.assign),
                arrivals: q.cases.len(),
                losses: q
                    .cases
                    .iter()
                    .filter_map(|v| match v.visit.value {
                        Holding::Lost(o) => Some(o),
                        _ => None,
                    })
                    .collect(),
                witness: q.failures.first().cloned(),
            };
            (q.at, answer)
        })
        .collect();
    let gaps = h
        .newlines
        .iter()
        .filter_map(|line| match line.at {
            Boundary::Gap(p) => Some((line.byte, line.row, p)),
            _ => None,
        })
        .collect();
    let label = columns[1].label.width();
    let digits = file.lines.len().to_string().len();
    let table = [
        (16 * label + 128).max(136 + 9 * digits),
        184 + 16 * label,
        84,
    ];
    Body {
        owner,
        instance: None,
        top: heading.first,
        bottom: syntax.outer.last,
        columns,
        calls,
        tokens,
        moments: vec![],
        intervals: vec![],
        branches: None,
        iteration: Some(Box::new(Chart {
            syntax,
            declarations: [f.bindings[0].token, f.bindings[1].token],
            beats,
            arrivals,
            questions,
            gaps,
            table,
        })),
    }
}
