//! Fold actual instructions between consecutive ports. A drop takes
//! the old occupant. A saved result and a moved argument cannot be
//! confused even on a trip through a shared block.
use super::*;

impl Schedule {
    pub(super) fn ordinary(&self, body: &Body<'_>, loc: Location) -> Vec<(Location, Option<Leg>)> {
        if loc != body.terminator_loc(loc.block) {
            return vec![(loc.successor_within_block(), None)];
        }
        let mut out: Vec<_> = body[loc.block]
            .terminator()
            .successors()
            .filter(|&to| !body[to].is_cleanup)
            .map(|to| {
                (
                    Location {
                        block: to,
                        statement_index: 0,
                    },
                    self.choices.get(&(loc.block, to)).copied(),
                )
            })
            .collect();
        out.sort_by_key(|(_, leg)| *leg);
        out
    }
}

#[derive(Clone)]
enum Pending {
    Result {
        local: Local,
        helper: usize,
    },
    Argument {
        local: Local,
        source: usize,
        receipt: Origin,
    },
}

#[derive(Clone)]
struct Frame {
    row: Visit,
    read: Option<usize>,
    pending: Option<Pending>,
    // Outer Option distinguishes a visited dead candidate from no
    // visit yet. The inner Option is the conditional payment.
    previous: Option<Option<Origin>>,
    paid: Option<Step>,
}

impl Frame {
    fn pay(&mut self, step: Step) -> Result<()> {
        ensure!(self.paid.replace(step).is_none(), "two steps between ports");
        Ok(())
    }

    fn apply(&mut self, b: &Body<'_>, program: &Program, loc: Location) -> Result<()> {
        let owner = Local::from_usize(2);
        let schedule = &program.schedule;
        let syntax = &program.syntax;
        let block = &b[loc.block];
        if let Some(stmt) = block.statements.get(loc.statement_index) {
            if let S::Assign(pair) = &stmt.kind {
                match pair.1 {
                    Rvalue::Use(Operand::Copy(p)) if p.local == Local::from_usize(1) => {
                        ensure!(
                            self.read.replace(syntax.test.start).is_none(),
                            "duplicate test"
                        );
                    }
                    Rvalue::Use(Operand::Move(p)) if p.local == owner => {
                        let Holding::Own(receipt) = self.row.value else {
                            bail!("missing input")
                        };
                        let action = &syntax.actions[schedule.moves[&loc]];
                        let source = action.variable.start;
                        self.row.value = Holding::Lost(Origin {
                            site: source,
                            age: Age::Here,
                        });
                        ensure!(
                            self.pending
                                .replace(Pending::Argument {
                                    local: pair.0.local,
                                    source,
                                    receipt,
                                })
                                .is_none(),
                            "argument overwrote an operand"
                        );
                    }
                    Rvalue::Use(Operand::Move(p)) if pair.0.local == owner => {
                        let Some(Pending::Result { local, helper }) = self.pending.take() else {
                            bail!("missing supplier")
                        };
                        ensure!(p.local == local, "wrong returned operand");
                        let a = &syntax.actions[schedule.stores[&loc]];
                        let target = a.variable.start;
                        let drop = self.previous.take().context("no old-value test")?;
                        self.pay(Step::Store {
                            target,
                            result: helper,
                            drop,
                        })?;
                        self.row.value = Holding::Own(Origin {
                            site: target,
                            age: Age::Here,
                        });
                        self.row.installed.insert(target);
                    }
                    _ => (),
                }
            }
            return Ok(());
        }
        match &block.terminator().kind {
            T::Drop { place, .. } if place.local == owner => {
                let old = match self.row.value {
                    Holding::Lost(_) => None,
                    Holding::Own(r) => Some(r),
                };
                ensure!(self.previous.replace(old).is_none(), "unpaid candidate");
            }
            T::Call {
                destination, args, ..
            } => {
                let call = syntax.actions[schedule.calls[&loc.block]].helper.start;
                match &**args {
                    [] => {
                        ensure!(
                            self.pending
                                .replace(Pending::Result {
                                    local: destination.local,
                                    helper: call,
                                })
                                .is_none(),
                            "call overwrote an operand"
                        );
                    }
                    [arg] => {
                        let Some(Pending::Argument {
                            local,
                            source,
                            receipt,
                        }) = self.pending.take()
                        else {
                            bail!("unsaved argument")
                        };
                        ensure!(
                            matches!(arg.node, Operand::Move(p) if p.local == local),
                            "different operand"
                        );
                        self.pay(Step::Take {
                            source,
                            argument: receipt,
                            call,
                        })?;
                    }
                    _ => bail!("unexpected arity"),
                }
            }
            T::Return => {
                let drop = self.previous.take().context("no closing drop candidate")?;
                let order = b.args_iter().map(|l| l.index() - 1).collect::<Vec<_>>();
                let order = order
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>()
                    .try_into()
                    .map_err(|_| anyhow::anyhow!("closing arguments"))?;
                self.pay(Step::Close { drop, order })?;
            }
            _ => (),
        }
        Ok(())
    }

    fn follow(&mut self, leg: Leg) -> Result<()> {
        let step = match leg {
            Leg::Entry => Step::Entry,
            Leg::Enter => Step::Enter {
                read: self.read.take().context("no test")?,
            },
            Leg::Leave => Step::Leave {
                read: self.read.take().context("no final test")?,
            },
            Leg::Back => {
                self.row.arrival = Arrival::Again;
                // Age only on the actual returning Goto. A move at
                // the same byte on re-entry creates a new loss.
                let earlier = |o: Origin| Origin {
                    site: o.site,
                    age: Age::Earlier,
                };
                self.row.value = match self.row.value {
                    Holding::Own(r) if r.age != Age::Argument => Holding::Own(earlier(r)),
                    Holding::Lost(r) => Holding::Lost(earlier(r)),
                    other => other,
                };
                Step::Back
            }
        };
        self.pay(step)
    }

    fn finish(self, next: Option<Point>) -> Result<Edge> {
        ensure!(
            self.pending.is_none() && self.previous.is_none() && self.read.is_none(),
            "private operand at a public port"
        );
        Ok(Edge {
            step: self.paid.context("no public transfer")?,
            next: next.map(|at| Visit { at, ..self.row }),
        })
    }
}

pub(super) fn walk(b: &Body<'_>, program: &Program) -> Result<Vec<Port>> {
    let site = program.names[1].token.start;
    let entry = Visit {
        at: Point::Before,
        arrival: Arrival::Entry,
        value: Holding::Own(Origin {
            site,
            age: Age::Argument,
        }),
        installed: BTreeSet::from([site]),
    };
    let g = &program.schedule;
    let mut pending = VecDeque::from([(Location::START, entry, 0)]);
    let mut ports = BTreeMap::new();
    while let Some((loc, here, rank)) = pending.pop_front() {
        ensure!(g.cuts.get(&loc) == Some(&here.at), "misplaced port");
        if ports.contains_key(&here) {
            continue;
        }
        let mut outgoing = vec![];
        let mut private = BTreeSet::new();
        let initial = Frame {
            row: here.clone(),
            read: None,
            pending: None,
            previous: None,
            paid: None,
        };
        let mut work = VecDeque::from([(loc, initial)]);
        while let Some((at, mut frame)) = work.pop_front() {
            ensure!(private.insert(at), "unlabelled cycle");
            frame.apply(b, program, at)?;
            let successors = g.ordinary(b, at);
            if successors.is_empty() {
                ensure!(
                    matches!(b[at.block].terminator().kind, T::Return),
                    "unfinished path"
                );
                outgoing.push(frame.finish(None)?);
                continue;
            }
            for (to, leg) in successors {
                let mut next = frame.clone();
                if let Some(leg) = leg {
                    next.follow(leg)?;
                }
                if let Some(&p) = g.cuts.get(&to) {
                    let edge = next.finish(Some(p))?;
                    pending.push_back((to, edge.next.clone().unwrap(), rank + 1));
                    outgoing.push(edge);
                } else {
                    work.push_back((to, next));
                }
            }
        }
        ports.insert(
            here.clone(),
            Port {
                here,
                rank,
                outgoing,
            },
        );
    }
    Ok(ports.into_values().collect())
}
