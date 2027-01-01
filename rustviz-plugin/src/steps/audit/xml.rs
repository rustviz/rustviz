//! Read a closed set of SVG elements, accounting for every attribute.
//! Unknown style, transform, namespace, text or child can change the
//! visible claim even if all of its data attributes are correct.
use super::*;
use roxmltree::{Document, Node};

pub(super) type Element<'a> = Node<'a, 'a>;
const SVG: &str = "http://www.w3.org/2000/svg";
const XML: &str = "http://www.w3.org/XML/1998/namespace";

#[derive(Clone)]
pub(super) struct Tag<'a> {
    el: Element<'a>,
    used: usize,
}

impl<'a> Tag<'a> {
    pub fn open(el: Element<'a>, name: &str) -> Result<Self> {
        ensure!(el.has_tag_name((SVG, name)), "expected <{name}>");
        ensure!(
            el.namespaces().len() == 1 && el.default_namespace() == Some(SVG),
            "unexpected namespace"
        );
        Ok(Self { el, used: 0 })
    }

    pub fn read(&mut self, key: &str) -> Result<&'a str> {
        self.used += 1;
        self.el
            .attribute(key)
            .with_context(|| format!("missing {key}"))
    }

    pub fn expect(&mut self, key: &str, expected: impl AsRef<str>) -> Result<()> {
        let s = self.read(key)?;
        ensure!(
            s == expected.as_ref(),
            "wrong {key} on <{}>",
            self.el.tag_name().name()
        );
        Ok(())
    }

    pub fn coord(&mut self, key: &str) -> Result<Px> {
        number(self.read(key)?)
    }

    pub fn finish(self) -> Result<()> {
        ensure!(
            self.used == self.el.attributes().len(),
            "extra attribute on <{}>",
            self.el.tag_name().name()
        );
        Ok(())
    }
}

pub(super) fn number(s: &str) -> Result<Px> {
    let n = s.parse::<Px>()?;
    ensure!(
        (0..=Px::MAX / 8).contains(&n) && s == n.to_string(),
        "not a coordinate"
    );
    Ok(n)
}

pub(super) fn children<'a, const N: usize>(el: Element<'a>) -> Result<[Element<'a>; N]> {
    el.children()
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| anyhow::anyhow!("expected {N} children on <{}>", el.tag_name().name()))
}

pub(super) fn text<'a>(el: Element<'a>) -> Result<&'a str> {
    let [only] = children(el)?;
    ensure!(only.is_text(), "a text node was required");
    only.text().context("missing text")
}

pub(super) fn leaf(el: Element<'_>, name: &str, attrs: &[(&str, &str)]) -> Result<()> {
    let mut tag = Tag::open(el, name)?;
    for &(k, v) in attrs {
        tag.expect(k, v)?;
    }
    tag.finish()?;
    ensure!(!el.has_children(), "unexpected content under <{name}>");
    Ok(())
}

pub(super) fn panel<'a>(
    doc: &'a Document<'a>,
    kind: &str,
    height: Px,
) -> Result<(Px, impl Iterator<Item = Element<'a>>)> {
    let [root] = children(doc.root())?;
    let mut tag = Tag::open(root, "svg")?;
    tag.expect("height", format!("{height}px"))?;
    let width = number(
        tag.read("width")?
            .strip_suffix("px")
            .context("expected width in pixels")?,
    )?;
    tag.expect("viewBox", format!("0 0 {width} {height}"))?;
    tag.expect("data-rv-panel", kind)?;
    ensure!(
        root.attribute((XML, "space")) == Some("preserve"),
        "whitespace"
    );
    tag.used += 1;
    tag.finish()?;
    let mut contents = root.children();
    let style = contents.next().context("no stylesheet")?;
    Tag::open(style, "style")?.finish()?;
    ensure!(
        text(style)? == super::super::style::stylesheet(),
        "wrong stylesheet"
    );
    Ok((width, contents))
}
