//! A dot at a field transfer never shares a track with another
//! transfer or a close. Even a one-line function keeps the remainder.
use super::{model::*, *};
use crate::steps::{
    parts::{Answer, Function, History, Mode, Place, Type},
    words::{Claim, Part},
};

struct Book<'a> {
    f: &'a Function,
    h: &'a History,
    lines: &'a Lines,
}

fn word(fact: Fact, part: Part, site: Site) -> Word {
    Word::new(fact, Claim::Part(Box::new(part)), site)
}

impl Book<'_> {
    fn name(&self, slot: Slot) -> String {
        self.f.bindings[slot].name.spelling.clone()
    }

    fn field(&self, k: usize) -> String {
        format!("{}.{}", self.name(0), self.f.product.fields[k].spelling)
    }

    fn token(&self, slot: Slot) -> Site {
        self.f.bindings[slot].name.token
    }

    fn loss(&self, slot: Slot) -> (String, usize) {
        (
            self.field(self.h.receipts[slot - 1].field),
            self.lines.number(self.f.statements[slot - 1].row),
        )
    }

    fn owner(&self, after: Slot, inspected: bool) -> Brush {
        if self
            .h
            .owners
            .iter()
            .any(|x| matches!(x,Place::Root(s) if *s<=after))
        {
            Brush::Missing
        } else if !self.f.bindings[0].mutable
            || self.h.loans.iter().any(|(&issue, l)| {
                issue <= after && (l.last > after || (!inspected && l.last == after))
            })
        {
            Brush::Double
        } else {
            Brush::Full
        }
    }

    fn remainder(&self, fact: Fact, after: Slot) -> Option<Word> {
        let mut present = vec![];
        let mut losses = vec![];
        let mut links = vec![];
        for (field, &owner) in self.h.owners.iter().enumerate() {
            if let Place::Root(s) = owner {
                if s <= after {
                    losses.push(self.loss(s));
                    links.push(self.f.statements[s - 1].selector.unwrap());
                    continue;
                }
            }
            present.push(self.field(field));
            links.push(self.f.product.fields[field].token);
        }
        if losses.is_empty() {
            return None;
        }
        let mut w = word(
            fact,
            Part::Remainder {
                owner: self.name(0),
                losses,
                present,
            },
            self.token(0),
        );
        w.pieces.extend(links);
        Some(w)
    }

    fn gap(&self, slot: Slot, g: &crate::steps::parts::Gap) -> Interval {
        let fact = Fact::Gap(g.at.first, slot);
        let token = self.token(slot);
        let mut words = vec![];
        let first = if slot == 0 {
            0
        } else {
            self.f.product.fields.len() + slot
        };
        let a = &g.answers[first];
        if slot == 0 {
            words.extend(self.remainder(fact, g.at.after));
        } else if let Some(issue) = self.h.receipts[slot - 1].issue {
            let field = self.h.loans[&issue].field;
            let lost = a.losses.first().map(|&s| self.loss(s).1);
            let mut w = word(
                fact,
                Part::Pointer {
                    name: self.name(slot),
                    path: self.field(field),
                    lost,
                },
                token,
            )
            .also(self.f.statements[issue - 1].selector.unwrap());
            if let Some(&s) = a.losses.first() {
                w = w.also(self.f.statements[s - 1].selector.unwrap());
            }
            words.push(w);
        }
        let edits = |answer: &Answer, name: String, copy: bool, site: Site| {
            word(
                fact,
                Part::Edits {
                    name,
                    copy,
                    read: answer.read,
                    exclusive: answer.mutable,
                    take: answer.take,
                    assign: answer.assign,
                },
                site,
            )
        };
        words.push(edits(
            a,
            self.name(slot),
            self.f.bindings[slot].ty == Type::Shared,
            token,
        ));
        if !self.f.bindings[slot].mutable {
            words.push(word(fact, Part::Fixed(self.name(slot)), token));
        }
        if slot == 0 {
            for field in &g.answers[1..=self.f.product.fields.len()] {
                let Place::Field(k) = field.place else {
                    unreachable!()
                };
                let site = self.f.product.fields[k].token;
                words.push(edits(field, self.field(k), false, site));
                for keeper in &field.keepers {
                    let end = self.h.loans[&keeper.issue].last;
                    let used = &self.f.statements[keeper.next - 1];
                    words.push(
                        word(
                            fact,
                            Part::Keeps {
                                name: self.name(keeper.holder),
                                path: self.field(k),
                                used: self.lines.number(used.row),
                                end: self.lines.number(self.f.statements[end - 1].inspection),
                            },
                            self.f.statements[keeper.issue - 1].selector.unwrap(),
                        )
                        .also(used.base)
                        .also(self.token(end)),
                    );
                }
                if let Some(next) = field.demand {
                    let use_ = &self.f.statements[next - 1];
                    words.push(
                        word(
                            fact,
                            Part::Needs {
                                path: self.field(k),
                                row: self.lines.number(use_.row),
                                borrowed: use_.mode == Mode::Borrow,
                            },
                            use_.selector.unwrap(),
                        )
                        .also(use_.base),
                    );
                }
            }
        }
        let brush = if a.mutable {
            Brush::Full
        } else if a.read {
            Brush::Double
        } else {
            Brush::Missing
        };
        Interval {
            first: g.at.first,
            last: g.at.last,
            brush,
            word: words.remove(0),
            more: words,
        }
    }

    fn column(&self, slot: Slot) -> Column {
        let b = &self.f.bindings[slot];
        let ty = match b.ty {
            Type::Product(_) => self.f.product.title.clone(),
            Type::String => "String".into(),
            Type::Shared => "&String".into(),
        };
        let label = self.name(slot);
        let heading = vec![word(
            Fact::Heading(slot),
            Part::Title {
                name: label.clone(),
                ty,
            },
            b.name.token,
        )];
        let invalid = slot
            .checked_sub(1)
            .and_then(|i| self.h.receipts[i].issue)
            .and_then(|issue| self.h.loans[&issue].loss)
            .map(Fact::Receipt);
        Column {
            label,
            heading,
            invalid,
            hidden: vec![],
        }
    }

    fn close(&self, c: &crate::steps::parts::Close, brace: Site) -> Moment {
        let slot = c.slot;
        let drops = c
            .drops
            .iter()
            .map(|d| match d.place {
                Place::Root(s) => self.name(s),
                Place::Field(k) => self.field(k),
            })
            .collect();
        let lost = if slot == 0 {
            self.h
                .owners
                .iter()
                .filter_map(|p| match p {
                    Place::Root(s) => Some(*s),
                    _ => None,
                })
                .collect::<Vec<_>>()
        } else {
            vec![]
        };
        let losses = lost.iter().map(|&s| self.loss(s)).collect();
        let mut w = word(
            Fact::End(slot),
            Part::Close {
                name: self.name(slot),
                drops,
                losses,
            },
            brace,
        )
        .also(self.token(slot));
        for d in &c.drops {
            w = w.also(self.f.product.fields[d.field].token);
        }
        for s in lost {
            w = w.also(self.f.statements[s - 1].selector.unwrap());
        }
        let mut words = vec![w];
        if slot == 0 {
            for gap in self.h.gaps.iter().filter(|g| g.at.before_brace.is_some()) {
                words.push(word(
                    Fact::Gap(gap.at.first, slot),
                    Part::BeforeBrace,
                    brace,
                ));
                let interval = self.gap(slot, gap);
                words.push(interval.word);
                words.extend(interval.more);
            }
        }
        Moment::dots(
            brace.last,
            vec![Dot {
                slot,
                installs: false,
                words,
                drop: (!c.drops.is_empty()).then_some(slot),
                after: None,
            }],
        )
    }
}

fn dot(slot: Slot, w: &Word, after: Brush, installs: bool) -> Dot {
    Dot {
        slot,
        installs,
        words: vec![w.clone()],
        drop: None,
        after: Some(after),
    }
}

fn transfer(row: usize, from: Port, to: Slot, word: Word, moved: bool, dots: Vec<Dot>) -> Moment {
    Moment {
        row,
        dots,
        arrow: Some(Arrow {
            from,
            to: Port::Column(to),
            moved,
            word,
            returns: vec![],
        }),
        signs: vec![],
    }
}

pub(super) fn body(lines: &Lines, owner: u32, heading: Site, f: &Function, h: &History) -> Body {
    let b = Book { f, h, lines };
    let mut tokens: Vec<_> = f
        .bindings
        .iter()
        .enumerate()
        .map(|(i, v)| (v.name.token, Port::Column(i)))
        .collect();
    let incoming = word(
        Fact::Receipt(0),
        Part::Incoming {
            name: b.name(0),
            ty: f.product.title.clone(),
        },
        b.token(0),
    )
    .also(f.product.name.token);
    let mut moments = vec![transfer(
        b.token(0).first,
        Port::Caller,
        0,
        incoming.clone(),
        true,
        vec![dot(0, &incoming, b.owner(0, true), true)],
    )];
    for (s, r) in f.statements.iter().zip(&h.receipts) {
        let id = r.into;
        let from = match r.from {
            Place::Root(i) => i,
            Place::Field(_) => 0,
        };
        tokens.push((s.base, Port::Column(from)));
        let into = b.name(id);
        let action = match r.mode {
            Mode::Move => Part::Move {
                path: b.field(r.field),
                into,
            },
            Mode::Borrow => Part::Borrow {
                path: b.field(r.field),
                into,
            },
            Mode::Copy => Part::Copy {
                from: b.name(from),
                into,
            },
        };
        let mut w = word(Fact::Receipt(id), action, s.base);
        if let Some(site) = s.selector {
            tokens.push((site, Port::Column(0)));
            w = w.also(site);
        }
        w = w.also(b.token(id));
        let mut dots = vec![
            dot(
                from,
                &w,
                if from == 0 {
                    b.owner(id, false)
                } else {
                    Brush::Double
                },
                false,
            ),
            dot(id, &w, Brush::Double, true),
        ];
        if r.mode == Mode::Move {
            for d in &mut dots {
                d.words.extend(b.remainder(Fact::Receipt(id), id));
            }
        }
        moments.push(transfer(
            s.row,
            Port::Column(from),
            id,
            w,
            r.mode == Mode::Move,
            dots,
        ));
        if let Some(issue) = r.issue {
            let loan = &h.loans[&issue];
            if loan.last == id {
                let still = h
                    .loans
                    .iter()
                    .any(|(&j, l)| j <= id && l.field == loan.field && l.last > id);
                let w = word(
                    Fact::Release(issue),
                    Part::Release {
                        path: b.field(loan.field),
                        holder: b.name(id),
                        still,
                    },
                    f.statements[issue - 1].selector.unwrap(),
                )
                .also(b.token(issue))
                .also(b.token(id));
                let dots = vec![
                    dot(id, &w, Brush::Double, false),
                    dot(0, &w, b.owner(id, true), false),
                ];
                moments.push(transfer(s.inspection, Port::Column(id), 0, w, false, dots));
            }
        }
    }
    let last = f.block.last;
    let brace = Site {
        first: last,
        last,
        start: f.block.end - 1,
        end: f.block.end,
    };
    moments.extend(h.closes.iter().map(|c| b.close(c, brace)));
    let columns = (0..f.bindings.len()).map(|s| b.column(s)).collect();
    let mut intervals: Vec<_> = f.bindings.iter().map(|_| vec![]).collect();
    for g in h.gaps.iter().filter(|g| g.at.before_brace.is_none()) {
        for (slot, col) in intervals.iter_mut().enumerate().take(g.at.after + 1) {
            col.push(b.gap(slot, g));
        }
    }
    Body {
        owner,
        instance: None,
        top: heading.first,
        bottom: last,
        columns,
        calls: BTreeMap::new(),
        tokens,
        moments,
        intervals,
        branches: None,
    }
}
