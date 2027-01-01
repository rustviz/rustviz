//! The central stem answers edits on every arrival. The side arrows
//! carry control. They have hovers, but never give permissions.
use super::*;
use crate::steps::{
    loops::{Age, Demand, Holding, Leg, Operation, Point, Step},
    page::iteration::{Beat, Chart, Question},
};

type Tip = (String, Vec<Site>);

fn last(s: Site) -> Site {
    Site {
        first: s.last,
        start: s.end - 1,
        ..s
    }
}

struct Diagram<'a> {
    chart: &'a Chart,
    y: BTreeMap<Beat, usize>,
    rows: &'a [Row],
    x: [usize; 2],
    names: [&'a str; 2],
}

impl Artist<'_> {
    pub(super) fn iteration(&mut self, c: &Chart, rows: &[Row]) {
        let d = Diagram {
            chart: c,
            rows,
            y: c.beats
                .iter()
                .map(|(&b, &(r, n))| (b, rows[r].first + 36 * n))
                .collect(),
            x: [self.fig.x[0], self.fig.x[1]],
            names: [
                &self.fig.body.columns[0].label,
                &self.fig.body.columns[1].label,
            ],
        };
        d.headings(self);
        d.rails(self);
        d.ports(self);
        d.events(self);
    }

    fn note(&mut self, kind: &str, dates: (usize, usize), fact: Fact, tip: Tip) -> String {
        self.linked(kind, dates, fact, vec![tip])
    }

    fn linked(
        &mut self,
        kind: &str,
        dates: (usize, usize),
        fact: Fact,
        claims: Vec<Tip>,
    ) -> String {
        let mut sites = vec![];
        let mut items = vec![];
        for (text, links) in claims {
            let mut pieces = vec![];
            for site in links {
                let n = sites.iter().position(|&s| s == site).unwrap_or_else(|| {
                    sites.push(site);
                    sites.len() - 1
                }) + 1;
                if !pieces.contains(&n) {
                    pieces.push(n);
                }
            }
            items.push(Item { text, pieces, fact });
        }
        let pieces = sites.iter().map(|s| self.index.ranges(*s)).collect();
        self.details(kind, dates.0, dates.1, Details { pieces, items })
    }
}

impl Diagram<'_> {
    fn headings(&self, a: &mut Artist<'_>) {
        for (slot, &name) in self.names.iter().enumerate() {
            let text = if slot == 0 {
                format!("{name} is an immutable bool binding. Passing it by value makes a copy.")
            } else {
                format!("{name} is a mutable String binding. Passing it by value moves the String.")
            };
            let row = a.fig.body.top;
            let attrs = a.note(
                "header",
                (row, row),
                Fact::Heading(slot),
                (text, vec![self.chart.declarations[slot]]),
            );
            let who = a.subject(Port::Column(slot));
            let (x, y) = (self.x[slot], a.fig.header + 5);
            write!(a.out,r#"<g {attrs} {who}><text class="label" x="{x}" y="{y}" text-anchor="middle">{}</text></g>"#,xml(name)).unwrap();
        }
    }

    fn site(&self, byte: usize) -> Site {
        self.chart
            .syntax
            .actions
            .iter()
            .find(|s| s.variable.start == byte)
            .map_or(self.chart.declarations[1], |a| a.variable)
    }

    fn answers(&self, a: &Artist<'_>, q: &Question, slot: usize) -> Vec<Tip> {
        let name = self.names[slot];
        let binding = vec![self.chart.declarations[slot]];
        let syntax = &self.chart.syntax;
        if slot == 0 {
            return vec![(format!("You can read or copy {name}. {name} isn't mut, so you can't borrow it mutably or assign to it."),binding)];
        }
        if q.read[slot] && q.take && q.assign[slot] {
            return vec![(
                format!("You can read {name}, borrow it mutably, move it or assign to it here."),
                binding,
            )];
        }
        let mut claims = vec![];
        if !q.read[slot] {
            let loss = q.losses[0];
            let at = self.site(loss.site);
            let row = at.first;
            let how = if q.losses.len() < q.arrivals {
                "may have moved"
            } else {
                "moved"
            };
            let when = match (q.at, loss.age) {
                (Point::After, _) => " in the loop",
                (_, Age::Earlier) => " in an earlier iteration",
                _ => "",
            };
            let mut links = vec![at];
            if !when.is_empty() {
                links.push(syntax.keyword);
            }
            claims.push((
                format!(
                    "{name} {how} on L{row}{when}. You can't read, borrow or move {name} here."
                ),
                links,
            ));
        } else {
            claims.push((
                format!("You can read {name} here or borrow it mutably."),
                binding.clone(),
            ));
            let why = q.witness.as_ref().unwrap();
            let reason = match why.needed {
                Demand::Edit => (
                    format!("You can't move {name} here. Rust checks a path back to this move in the next iteration with no new value for {name}."),
                    vec![self.chart.declarations[slot],last(syntax.body),syntax.keyword]
                ),
                Demand::Written(byte) => {
                    let t = syntax.actions.iter().find(|t| t.variable.start == byte).unwrap();
                    let helper = &a.fig.body.calls[&t.helper.start].0;
                    let line = t.variable.first;
                    let mut links = vec![t.helper, t.variable];
                    if why.route.contains(&Leg::Back) {
                        links.extend([last(syntax.body),syntax.keyword]);
                        (format!("You can't move {name} here. Rust checks a path where {helper}({name}) on L{line} needs it in the next iteration."),links)
                    } else {
                        (format!("Moving {name} here would break {helper}({name}) on L{line}."),links)
                    }
                }
            };
            claims.push(reason);
        }
        if q.assign[slot] {
            claims.push((format!("You can assign to {name} here."), binding));
        }
        claims
    }

    fn rails(&self, a: &mut Artist<'_>) {
        use Beat::*;
        for slot in 0..2 {
            let x = self.x[slot];
            let who = a.subject(Port::Column(slot));
            let thin = |a: &mut Artist<'_>, mut y: usize, z: usize| {
                if y == z {
                    return;
                }
                let header = y == self.y[&Arrivals];
                let site = if header {
                    self.chart.syntax.keyword
                } else {
                    self.chart.declarations[slot]
                };
                let word = if header {
                    "Rust checks a path into the body and a path out of the loop."
                } else {
                    "RustViz offers no edit on this part of the line."
                };
                // A hit rectangle must stop before a read, transfer
                // or the hollow centre of a conditional drop.
                let mut ends = self
                    .y
                    .iter()
                    .filter_map(|(&beat, &at)| {
                        let here = matches!((beat, slot), (Read, 0) | (Action(_), 1));
                        (here && y < at && at < z).then_some(at)
                    })
                    .collect::<Vec<_>>();
                ends.push(z);
                for end in ends {
                    let row = |at| self.rows[1..].partition_point(|r| r.last < at) + 1;
                    let attrs = a.note(
                        "between",
                        (row(y), row(end)),
                        Fact::At(site.start),
                        (word.into(), vec![site]),
                    );
                    a.segment(
                        &format!(r#"{attrs} opacity="0.42" {who} "#),
                        Brush::Control,
                        true,
                        (x, y),
                        (x, end),
                        Some([(x, y + 9), (x, end - 9)]),
                    );
                    y = end;
                }
            };
            // Split at every offered newline, including empty lines.
            let mut ends = [self.y[&Argument(slot)], self.y[&Test], self.y[&After]];
            for &(byte, row, point) in &self.chart.gaps {
                let q = &self.chart.questions[&point];
                let from = self.rows[row - 1].last;
                let to = self.rows[row].first;
                let i = match point {
                    Point::Before => 0,
                    Point::Body(_) => 1,
                    Point::After => 2,
                    _ => unreachable!(),
                };
                thin(a, ends[i], from);
                let tips = self.answers(a, q, slot);
                let attrs = a.linked("line", (row - 1, row), Fact::Gap(byte, slot), tips);
                let brush = if q.exclusive[slot] {
                    Brush::Full
                } else if q.read[slot] {
                    Brush::Double
                } else {
                    Brush::Missing
                };
                a.segment(
                    &format!(r#"{attrs} {who} data-rv-gap="{byte}" "#),
                    brush,
                    true,
                    (x, from),
                    (x, to),
                    Some([(x, from + 9), (x, to - 9)]),
                );
                ends[i] = to;
            }
            thin(a, ends[0], self.y[&Arrivals]);
            thin(a, self.y[&Arrivals], self.y[&Test]);
            thin(a, ends[1], self.y[&Back]);
            thin(a, ends[2], self.y[&Close(slot)]);
        }
    }

    fn ports(&self, a: &mut Artist<'_>) {
        use Beat::*;
        let s = &self.chart.syntax;
        let (head, read, test) = (self.y[&Arrivals], self.y[&Read], self.y[&Test]);
        let (back, after) = (self.y[&Back], self.y[&After]);
        let at = s.test.first;
        let name = self.names[0];
        let check = a.note(
            "dot",
            (at, at),
            Fact::At(s.test.start),
            (
                format!("The loop reads {name}. Reading a bool leaves it available."),
                vec![s.test],
            ),
        );
        let paint = a.subject(Port::Column(0));
        write!(
            a.out,
            r#"<g {check} {paint}><circle cx="{}" cy="{read}" r="6" fill="var(--ink)"/></g>"#,
            self.x[0]
        )
        .unwrap();
        for slot in 0..2 {
            let x = self.x[slot];
            let who = a.subject(Port::Column(slot));
            for returning in [true, false] {
                let (kind, from, to, side, word, links) = if returning {
                    ("back",back,head,x-76,
                        "The end of the body leads back to the test. Rust checks both outcomes again.",
                        vec![last(s.body),s.keyword])
                } else {
                    (
                        "leave",
                        test,
                        after,
                        x + 76,
                        "This path leaves the loop. It also covers zero iterations.",
                        vec![s.keyword, last(s.body)],
                    )
                };
                let key = links[0].start;
                let attrs = a.note(
                    kind,
                    (s.keyword.first, s.body.last),
                    Fact::At(key),
                    (word.into(), links),
                );
                let (tip, base) = if returning {
                    (x - 6, x - 15)
                } else {
                    (x + 6, x + 15)
                };
                let path = format!("{x},{from} {side},{from} {side},{to} {tip},{to}");
                write!(a.out,r#"<g {attrs} {who}><polyline class="hit" stroke-width="11" points="{path}"/><polyline points="{path}" fill="none" stroke="var(--ink)" stroke-width="2"/><polyline points="{base},{} {tip},{to} {base},{}" fill="none" stroke="var(--ink)" stroke-width="2"/>"#,to-6,to+6).unwrap();
                for cy in [from, to] {
                    write!(a.out,r#"<circle cx="{x}" cy="{cy}" r="5" stroke="var(--ink)" stroke-width="2" fill="var(--rv-bg)"/>"#).unwrap();
                }
                a.out.push_str("</g>");
            }
        }
    }

    fn events(&self, a: &mut Artist<'_>) {
        use Beat::*;
        let [c, name] = self.names;
        let [condition, owner] = self.chart.declarations;
        let s = &self.chart.syntax;
        for (slot, site) in [condition, owner].into_iter().enumerate() {
            let beat = Argument(slot);
            let tip = if slot == 0 {
                format!("{c} gets a copy from the caller.")
            } else {
                format!("The caller moves a String into {name}.")
            };
            let word = (tip, vec![site]);
            self.arrow(
                a,
                beat,
                Port::Caller,
                Port::Column(slot),
                Fact::At(site.start),
                &word,
            );
            self.dot(a, beat, slot, Fact::At(site.start), word, 0);
        }

        for (i, item) in s.actions.iter().enumerate() {
            let beat = Action(i);
            let id = item.helper.start;
            let helper = &a.fig.body.calls[&id].0;
            let mut links = vec![item.variable, item.helper];
            let mut drops = 0;
            let replace = item.kind == Operation::Replace;
            for (j, v) in self.chart.arrivals.iter().enumerate() {
                match v.actions[i] {
                    Step::Store { drop: Some(o), .. } => {
                        links.push(self.site(o.site));
                        drops |= 1 << j;
                    }
                    Step::Take { argument, .. } => links.push(self.site(argument.site)),
                    _ => (),
                }
            }
            let text = if replace {
                match drops {
                    3 => format!("After {helper} returns, the old String in {name} is dropped. The new String moves into {name}."),
                    1 => {
                        let Holding::Lost(loss) = self.chart.arrivals[1].header else { unreachable!() };
                        let token = self.site(loss.site);
                        let row = token.first;
                        links.extend([token,s.keyword]);
                        format!("The old String is dropped here only in the first iteration. After that, {name} has already moved on L{row}. The String returned by {helper} moves into {name}.")
                    }
                    _ => format!("The String returned by {helper} moves into {name}.")
                }
            } else {
                format!("The String in {name} moves into {helper}.")
            };
            let word = (text, links);
            let fact = Fact::At(item.variable.start);
            let call = Port::Function(id);
            let column = Port::Column(1);
            let (from, to) = if replace {
                (call, column)
            } else {
                (column, call)
            };
            self.arrow(a, beat, from, to, fact, &word);
            self.dot(a, beat, 1, fact, word, drops);
            let row = self.chart.beats[&beat].0;
            let attrs = a.note(
                "fn",
                (row, row),
                Fact::Function(id),
                (format!("Call to {helper}."), vec![item.helper]),
            );
            let who = a.subject(call);
            let x = if replace {
                self.x[1] + 46
            } else {
                self.x[1] - 46
            };
            let y = self.y[&beat];
            write!(a.out,r#"<g {attrs} {who}><rect x="{}" y="{}" width="20" height="26" fill="transparent"/><text class="fn-sign" text-anchor="middle" x="{x}" y="{}">ƒ</text></g>"#,x-10,y-13,y+6).unwrap();
        }

        let mut drops = 0;
        let mut links = vec![owner, last(s.outer)];
        for (j, v) in self.chart.arrivals.iter().enumerate() {
            if let Some(r) = v.close {
                links.push(self.site(r.site));
                drops |= 1 << j;
            } else if let Holding::Lost(r) = v.header {
                links.push(self.site(r.site));
            }
        }
        let text = match drops {
            3 => format!("{name} goes out of scope. Its String is dropped here."),
            1 => {
                let Holding::Lost(loss) = self.chart.arrivals[1].header else {
                    unreachable!()
                };
                let row = self.site(loss.site).first;
                links.push(s.keyword);
                format!("{name} goes out of scope. Its String is dropped here only if the loop has zero iterations. Otherwise {name} has moved on L{row}.")
            }
            _ => format!("{name} goes out of scope with no String to drop."),
        };
        self.dot(a, Close(1), 1, Fact::End(1), (text, links), drops);
        self.dot(
            a,
            Close(0),
            0,
            Fact::End(0),
            (
                format!("{c} goes out of scope after {name}. A bool has no destructor."),
                vec![condition, owner, last(s.outer)],
            ),
            0,
        );
    }

    fn arrow(&self, a: &mut Artist<'_>, beat: Beat, from: Port, to: Port, fact: Fact, word: &Tip) {
        let row = self.chart.beats[&beat].0;
        let attrs = a.note("arrow", (row, row), fact, word.clone());
        let who = a.subject(from);
        let target = hash(a.fig.body.owner, to);
        let label = xml(&a.label(to));
        let y = self.y[&beat];
        let x = self.x[if to == Port::Column(0) { 0 } else { 1 }];
        let (event, points, end) = match from {
            Port::Caller => (
                "init_ref_param",
                format!("{},{} {},{y} {},{y}", x + 36, y - 10, x + 36, x + 7),
                x + 7,
            ),
            Port::Column(_) => ("move", format!("{},{y} {},{y}", x - 7, x - 36), x - 36),
            _ => ("move", format!("{},{y} {},{y}", x + 36, x + 9), x + 9),
        };
        let width = if to == Port::Column(0) { 2 } else { 4 };
        write!(a.out,r#"<g {attrs} {who} data-rv-to="{target}" data-rv-to-label="{label}" data-rv-event="{event}"><polyline class="hit" points="{points}" stroke-width="11"/><polyline class="shaft arrow-shaft" points="{points}" stroke-width="{width}"/><polygon class="arrow-head" points="{end},{y} {},{} {},{}"/></g>"#,end+9,y-5,end+9,y+5).unwrap();
    }

    fn dot(&self, a: &mut Artist<'_>, beat: Beat, slot: usize, fact: Fact, word: Tip, drops: u8) {
        let row = self.chart.beats[&beat].0;
        let attrs = a.note("dot", (row, row), fact, word);
        let who = a.subject(Port::Column(slot));
        let (x, y) = (self.x[slot], self.y[&beat]);
        let drop = match drops {
            3 => r#" data-rv-drop="true""#,
            1 => r#" data-rv-drop="may""#,
            _ => "",
        };
        let radius = if drops == 1 { 8 } else { 6 };
        write!(
            a.out,
            r#"<g {attrs} {who}{drop}><circle cx="{x}" cy="{y}" r="{radius}" fill="var(--ink)"/>"#
        )
        .unwrap();
        if drops != 0 {
            let points = format!("{},{} {},{} {},{}", x - 4, y - 2, x + 4, y - 2, x, y + 4);
            if drops == 1 {
                write!(a.out,r#"<polygon class="possible" fill="none" stroke="var(--rv-drop-notch)" stroke-linejoin="round" stroke-width="2" points="{points}"/>"#).unwrap();
            } else {
                write!(a.out, r#"<polygon class="notch" points="{points}"/>"#).unwrap();
            }
        }
        a.out.push_str("</g>");
    }
}
