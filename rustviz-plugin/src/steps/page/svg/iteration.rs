//! Draw one cycle. Thin control rails carry no edit. All stroke
//! permissions and edit cells are shared by the two arrival rows.
use super::*;
use crate::steps::{
    loops::{Age, Demand, Holding, Leg, Operation, Origin, Point, Step},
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
        if let Some(name) = &self.fig.body.instance {
            write!(
                self.out,
                r#"<text class="instance" x="{}" y="{}">{}</text>"#,
                self.fig.left,
                self.fig.header + 5,
                xml(name)
            )
            .unwrap();
        }
        d.headings(self);
        d.rails(self);
        d.ports(self);
        d.table(self);
        d.events(self);
    }

    fn note(&mut self, kind: &str, dates: (usize, usize), fact: Fact, tip: Tip) -> String {
        let mut sites = vec![];
        for site in tip.1 {
            if !sites.contains(&site) {
                sites.push(site);
            }
        }
        let pieces = sites.iter().map(|s| self.index.ranges(*s)).collect();
        let item = Item {
            text: tip.0,
            pieces: (1..=sites.len()).collect(),
            fact,
        };
        self.details(
            kind,
            dates.0,
            dates.1,
            Details {
                pieces,
                items: vec![item],
            },
        )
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

    fn read(&self, a: &Artist<'_>, q: &Question, slot: usize, moving: bool) -> Tip {
        let name = self.names[slot];
        let mut links = vec![self.chart.declarations[slot]];
        let syntax = &self.chart.syntax;
        if slot == 0 {
            return (format!("You can read or copy {name}. {name} isn't mut, so you can't borrow it mutably or assign to it."),links);
        }
        if !q.read[slot] {
            let loss = q.losses[0];
            let at = self.site(loss.site);
            let row = a.index.lines.number(at.first);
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
            let verb = if moving { "move" } else { "use" };
            links = vec![at];
            if !when.is_empty() {
                links.push(syntax.keyword);
            }
            return (
                format!("{name} {how} on L{row}{when}, so you can't {verb} {name} here."),
                links,
            );
        }
        if !moving {
            return (
                format!("You can read {name} here or borrow it mutably."),
                links,
            );
        }
        if q.take {
            return (format!("You can move {name} here."), links);
        }
        let why = q.witness.as_ref().unwrap();
        match why.needed {
            Demand::Edit => {
                links.extend([last(syntax.body), syntax.keyword]);
                (format!("You can't move {name} here. Rust checks a path back to this move in a later iteration with no new value for {name}."),links)
            }
            Demand::Written(byte) => {
                let t = syntax
                    .actions
                    .iter()
                    .find(|t| t.variable.start == byte)
                    .unwrap();
                let helper = &a.fig.body.calls[&t.helper.start].0;
                let line = a.index.lines.number(t.variable.first);
                links = vec![t.helper, t.variable];
                if why.route.contains(&Leg::Back) {
                    links.extend([last(syntax.body), syntax.keyword]);
                    (format!("A later iteration can use {name} in {helper} on L{line}. You can't move {name} here."),links)
                } else {
                    (
                        format!("Moving {name} here would break {helper}({name}) on L{line}."),
                        links,
                    )
                }
            }
        }
    }

    fn rails(&self, a: &mut Artist<'_>) {
        use Beat::*;
        for slot in 0..2 {
            let x = self.x[slot];
            let who = a.subject(Port::Column(slot));
            let thin = |a: &mut Artist<'_>, y, z| {
                if y < z {
                    a.segment(
                        &format!(r#"data-rv-kind="connector" pointer-events="none" {who} "#),
                        Brush::Control,
                        (x, y),
                        (x, z),
                        None,
                    );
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
                let tip = self.read(a, q, slot, false);
                let attrs = a.note("line", (row - 1, row), Fact::Gap(byte, slot), tip);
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
                    (x, from),
                    (x, to),
                    Some([(x, from + 9), (x, to - 9)]),
                );
                ends[i] = to;
                if slot == 1 {
                    self.cells(a, q, row, byte, from.midpoint(to));
                }
            }
            thin(a, ends[0], self.y[&Arrivals]);
            thin(a, self.y[&Arrivals], self.y[&Test]);
            thin(a, ends[1], self.y[&Back]);
            thin(a, ends[2], self.y[&Close(slot)]);
        }
    }

    fn cells(&self, a: &mut Artist<'_>, q: &Question, row: usize, byte: usize, y: usize) {
        let w = self.chart.table.iter().sum::<usize>() / 2;
        let name = self.names[1];
        for (i, (title, yes)) in [("Move", q.take), ("Assign", q.assign[1])]
            .into_iter()
            .enumerate()
        {
            let tip = if i == 0 {
                self.read(a, q, 1, true)
            } else {
                (
                    format!("You can assign to {name} here."),
                    vec![self.chart.declarations[1]],
                )
            };
            let attrs = a.note(
                if i == 0 { "move" } else { "assign" },
                (row - 1, row),
                Fact::Gap(byte, 1),
                tip,
            );
            let who = a.subject(Port::Column(1));
            let left = self.x[1] + 112 + i * w;
            let verdict = if yes { "Yes" } else { "No" };
            let stroke = if yes {
                "var(--rv-struct-stroke)"
            } else {
                "var(--rv-code)"
            };
            let name = xml(name);
            write!(a.out,r#"<g {attrs} {who} data-rv-gap="{byte}"><rect x="{}" y="{}" width="{}" height="24" rx="5" fill="var(--rv-bg)" stroke="{stroke}"/><text x="{}" y="{}" style="font-size:12px">{title} {name}</text><text x="{}" y="{}" style="font-size:12px;font-weight:bold" text-anchor="end">{verdict}</text></g>"#,left+2,y-12,w-8,left+12,y+4,left+w-16,y+4).unwrap();
        }
    }

    fn ports(&self, a: &mut Artist<'_>) {
        use Beat::*;
        let s = &self.chart.syntax;
        let y = self.y[&Arrivals];
        let read = self.y[&Read];
        let h = self.y[&Test];
        let b = self.y[&Back];
        let z = self.y[&After];
        let row = s.test.first;
        let end = s.body.last;
        for slot in 0..2 {
            let x = self.x[slot];
            let who = a.subject(Port::Column(slot));
            let name = self.names[slot];
            let short = r#"style="font-size:12px""#;
            let entry = a.note(
                "leg",
                (row, row),
                Fact::Way(s.keyword.start, 0),
                (
                    format!("The first test receives {name} from the caller."),
                    vec![self.chart.declarations[slot], s.keyword],
                ),
            );
            write!(a.out,r#"<g {entry} {who} data-rv-ways="1"><text {short} x="{}" y="{}" text-anchor="end">Entry</text></g>"#,x-10,y+4).unwrap();
            let again = a.note(
                "leg",
                (row, row),
                Fact::Way(s.keyword.start, 1),
                (
                    "Control returns here after the body. Rust checks both outcomes again.".into(),
                    vec![last(s.body), s.keyword],
                ),
            );
            write!(a.out,r#"<g {again} {who} data-rv-ways="2"><polyline points="{},{} {},{} {},{}" stroke="var(--ink)" fill="none" stroke-width="2"/><text {short} x="{}" y="{}">Again 1</text></g>"#,x+16,y-5,x+9,y,x+16,y+5,x+22,y+4).unwrap();
            let test = a.note(
                "test",
                (row, row),
                Fact::At(s.test.start),
                (
                    "Rust checks both outcomes at each test, even when the value stays the same."
                        .into(),
                    vec![s.keyword, s.test],
                ),
            );
            write!(
                a.out,
                r#"<g {test} {who}><text {short} x="{}" y="{}">Test 1</text></g>"#,
                x + 10,
                read + 4
            )
            .unwrap();
            if slot == 0 {
                let fact = Fact::At(s.test.start);
                let read_word = a.note(
                    "dot",
                    (row, row),
                    fact,
                    (
                        format!("The loop reads {name}. Reading a bool leaves it available."),
                        vec![s.test],
                    ),
                );
                write!(a.out,r#"<g {read_word} {who}><circle cx="{x}" cy="{read}" r="6" fill="var(--ink)"/></g>"#).unwrap();
            }
            let body = a.note(
                "enter",
                (row, row),
                Fact::At(s.keyword.start),
                ("Enter the body.".into(), vec![s.keyword]),
            );
            write!(
                a.out,
                r#"<g {body} {who}><text {short} x="{}" y="{}" text-anchor="end">Body</text></g>"#,
                x - 10,
                h + 4
            )
            .unwrap();
            let leave = a.note(
                "leave",
                (row, end),
                Fact::At(s.keyword.start),
                (
                    "This way leads past the loop. It also covers zero iterations.".into(),
                    vec![s.keyword, last(s.body)],
                ),
            );
            let path = format!("{x},{h} {},{h} {},{z} {},{z}", x + 92, x + 92, x + 6);
            write!(a.out,r#"<g {leave} {who}><polyline class="hit" stroke-width="11" points="{path}"/><polyline points="{path}" fill="none" stroke="var(--ink)" stroke-width="2"/><polyline points="{},{} {},{} {},{}" fill="none" stroke="var(--ink)" stroke-width="2"/><text {short} x="{}" y="{}">Leave</text></g>"#,x+14,z-5,x+6,z,x+14,z+5,x+28,h-6).unwrap();
            let back = a.note(
                "back",
                (end, end),
                Fact::At(s.body.end - 1),
                (
                    "Back to Again 1. This carries control. No value changes hands.".into(),
                    vec![last(s.body), s.keyword],
                ),
            );
            write!(a.out,r#"<g {back} {who}><circle cx="{x}" cy="{b}" r="5" stroke="var(--ink)" stroke-width="2" fill="var(--rv-bg)"/><text {short} x="{}" y="{}">Back to 1</text></g>"#,x+10,b+4).unwrap();
            let after = a.note(
                "after",
                (end, end),
                Fact::At(s.body.end - 1),
                (
                    "Only Leave continues below the loop.".into(),
                    vec![s.keyword, last(s.body)],
                ),
            );
            write!(a.out,r#"<g {after} {who}><text {short} x="{}" y="{}" text-anchor="end">After</text></g>"#,x-10,z+4).unwrap();
            write!(a.out,r#"<g data-rv-kind="fork" {who} pointer-events="none" stroke="var(--ink)" fill="var(--rv-bg)" stroke-width="2">"#).unwrap();
            for cy in [y, h, z] {
                write!(a.out, r#"<circle cx="{x}" cy="{cy}" r="5"/>"#).unwrap();
            }
            a.out.push_str("</g>");
        }
    }

    fn table(&self, a: &mut Artist<'_>) {
        use Beat::*;
        let [first, second, _] = self.chart.table;
        let w = self.chart.table.iter().sum::<usize>();
        let left = self.x[1] + 112;
        let s = &self.chart.syntax;
        let label = self.names[1];
        let row = s.test.first;
        for (index, beat) in [Arrivals, Read, Test].into_iter().enumerate() {
            let y = self.y[&beat];
            let (attrs, cells) = if index == 0 {
                let tag = a.note("summary",(row,row),Fact::At(s.keyword.start),
                    ("Select Entry or Again to follow the old values. The edit answers must work for both.".into(),vec![s.keyword,s.test]));
                (
                    tag,
                    [
                        format!("{label} at test 1"),
                        "Body → Back".into(),
                        "Leave".into(),
                    ],
                )
            } else {
                let n = index - 1;
                let part = &self.chart.arrivals[n];
                let route = ["Entry", "Again"][n];
                let mut links = vec![s.keyword];
                let state = match part.header {
                    Holding::Own(Origin {
                        age: Age::Argument, ..
                    }) => {
                        links.push(self.chart.declarations[1]);
                        "caller".to_owned()
                    }
                    Holding::Own(r) => {
                        let at = self.site(r.site);
                        links.push(at);
                        format!("set L{}", a.index.lines.number(at.first))
                    }
                    Holding::Lost(r) => {
                        let at = self.site(r.site);
                        links.push(at);
                        format!("moved L{}", a.index.lines.number(at.first))
                    }
                };
                let mut actions = vec![];
                for (i, step) in part.actions.iter().enumerate() {
                    links.push(s.actions[i].variable);
                    if let Step::Store { drop, .. } = step {
                        if drop.is_some() {
                            actions.push("drop");
                        }
                        actions.push("set");
                    } else {
                        actions.push("move");
                    }
                }
                let body = if actions.is_empty() {
                    "empty".to_owned()
                } else {
                    actions.join(", ")
                };
                let leave = if part.close.is_some() {
                    "drop"
                } else {
                    "no drop"
                };
                links.push(last(s.outer));
                let about = if n == 0 {
                    "Entry comes from the caller."
                } else {
                    "Again comes from the end of the body."
                };
                let tip = format!("{about} The middle column follows the body. Leave shows whether a String is dropped at function close.");
                let tag = a.note(
                    "leg",
                    (row, row),
                    Fact::Way(s.keyword.start, n),
                    (tip, links),
                );
                (
                    format!(r#"{tag} data-rv-ways="{}""#, n + 1),
                    [format!("{route} · {state}"), body, leave.into()],
                )
            };
            let weight = if index == 0 { "bold" } else { "normal" };
            write!(a.out,r#"<g {attrs}><rect x="{left}" y="{}" width="{}" height="26" rx="4" fill="var(--rv-code)" fill-opacity="{}"/>"#,y-13,w-4,if index==0 {"0.10"} else {"0.04"}).unwrap();
            for (value, x) in cells
                .iter()
                .zip([left, left + first, left + first + second])
            {
                write!(
                    a.out,
                    r#"<text x="{}" y="{}" style="font-size:12px;font-weight:{weight}">{}</text>"#,
                    x + 8,
                    y + 4,
                    xml(value)
                )
                .unwrap();
            }
            a.out.push_str("</g>");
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
                let first = match drops {
                    3 => format!("After {helper} returns, the old String in {name} is dropped. "),
                    1 => format!("After {helper} returns, the old String in {name} is dropped on Entry only. "),
                    _ => String::new(),
                };
                if first.is_empty() {
                    format!("The String returned by {helper} moves into {name}.")
                } else {
                    format!("{first}The new String moves into {name}.")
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
            1 => format!(
                "{name} goes out of scope. Its String is dropped here only on Leave from Entry."
            ),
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
            3 => r#" data-rv-ways="3" data-rv-drop="true" data-rv-drop-ways="3""#,
            1 => r#" data-rv-ways="3" data-rv-drop="may" data-rv-drop-ways="1""#,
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
        if drops == 1 {
            let label = xml(self.names[1]);
            let text = if matches!(beat, Beat::Action(_)) {
                format!("old {label}, Entry only")
            } else {
                format!("{label}, Entry only")
            };
            write!(
                a.out,
                r#"<text class="drop-label" x="{}" y="{}" style="font-size:12px">{text}</text>"#,
                self.x[1] + 120,
                y + 4
            )
            .unwrap();
        }
    }
}
