extern crate semver;
extern crate pulldown_cmark;
extern crate pulldown_cmark_to_cmark;

// mdbook 0.5 split its API into per-purpose crates. Preprocessors
// pull `Book`/`BookItem`/`Chapter` + the `Preprocessor` trait from
// `mdbook-preprocessor`; the markdown helpers (notably
// `new_cmark_parser`) moved into `mdbook-markdown`. Errors surface
// as `anyhow::Error` (re-exported under `errors::Error`).
//
// 0.4's `CmdPreprocessor::parse_input(stdin)` helper was retired:
// in 0.5 `CmdPreprocessor` is the *invocation*-side type (used by
// mdbook to spawn a preprocessor), not the parsing-side helper a
// preprocessor would use to read stdin. The wire format is just a
// JSON-encoded `(PreprocessorContext, Book)` tuple, so we
// deserialize that directly with serde_json.
use mdbook_preprocessor::book::{Book, Chapter};
use mdbook_preprocessor::errors::Error;
use mdbook_preprocessor::{Preprocessor, PreprocessorContext};

use crate::Result;
use crate::cfg::Cfg;

use core::str;
use std::path::Path;
use std::fs;
use rustviz_lib::{key, Rustviz};

/// Keeps the embedded panels on the book's theme (see the file).
const THEME_JS: &str = include_str!("theme.js");

/// RustViz version stamped on figure ids and telemetry events.
const RV_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Book-wide telemetry settings, `None` unless `telemetry-endpoint` is set.
pub struct Telemetry {
	/// `<script>` tags (config + rv-telemetry.js) added to every chapter.
	script: String,
}

impl Telemetry {
	pub fn from_cfg(cfg: &Cfg) -> Option<Telemetry> {
		let endpoint = cfg.telemetry_endpoint.trim();
		if endpoint.is_empty() {
			return None;
		}
		let consent = match cfg.telemetry_consent.as_str() {
			"notice" => "notice",
			"opt-in" => "opt-in",
			other => {
				warn!("telemetry-consent = {:?} is not \"opt-in\" or \"notice\"; using \"opt-in\"", other);
				"opt-in"
			}
		};
		let mut config = serde_json::json!({
			"endpoint": endpoint,
			"consent": consent,
			"rvVersion": RV_VERSION,
		});
		if !cfg.telemetry_respect_privacy_signals {
			config["respectPrivacySignals"] = false.into();
		}
		if !cfg.telemetry_privacy_url.is_empty() {
			config["privacyUrl"] = cfg.telemetry_privacy_url.clone().into();
		}
		if !cfg.telemetry_surface.is_empty() {
			config["surface"] = cfg.telemetry_surface.clone().into();
		}
		if !cfg.telemetry_study_text.is_empty() {
			config["studyText"] = cfg.telemetry_study_text.clone().into();
		}
		// `</` can't appear inside a <script> element's text.
		let config = config.to_string().replace("</", "<\\/");
		Some(Telemetry {
			script: format!(
				"<script>window.RV_TELEMETRY_CONFIG = {};</script>\n<script>\n{}\n</script>\n",
				config,
				rustviz_lib::TELEMETRY_JS
			),
		})
	}
}

/// figure_id of a snippet: the first 16 hex digits of
/// SHA-256(snippet + "\n" + RustViz version). rv-telemetry.js computes the
/// same for playground programs; keep the two in sync.
pub fn figure_id(code: &str) -> String {
	use sha2::{Digest, Sha256};
	let digest = Sha256::digest(format!("{}\n{}", code, RV_VERSION).as_bytes());
	digest.iter().take(8).map(|b| format!("{:02x}", b)).collect()
}

/// `<script>…</script>` block carrying the tooltip + cross-panel
/// highlighting glue and the theme sync. The helpers JS lives in
/// `rustviz-lib/src/helpers.js` and is shared with the `rustviz` CLI's
/// `--html` mode — keep the SVG schema in sync with both consumers.
fn helpers_script() -> String {
    format!("<script>\n{}\n{}\n</script>", rustviz_lib::HELPERS_JS, THEME_JS)
}

pub struct RustvizPlugin;

impl RustvizPlugin {
	pub fn handle_preprocessing(&self) -> Result {
		use semver::{Version, VersionReq};
		use std::io::{stdin, stdout};

		// Wire format is JSON: `[PreprocessorContext, Book]` — see
		// mdbook-driver/src/builtin_preprocessors/cmd.rs for the
		// matching `serde_json::to_writer(writer, &(ctx, book))`.
		let (ctx, book): (PreprocessorContext, Book) = serde_json::from_reader(stdin())?;
		let current = Version::parse(&ctx.mdbook_version)?;
		let built = VersionReq::parse(&format!("~{}", mdbook_preprocessor::MDBOOK_VERSION))?;

		if ctx.mdbook_version != mdbook_preprocessor::MDBOOK_VERSION && !built.matches(&current) {
			warn!(
				"The {} plugin was built against version {} of mdbook, \
				      but we're being called from version {}, so may be incompatible.",
				self.name(),
				mdbook_preprocessor::MDBOOK_VERSION,
				ctx.mdbook_version
			);
		}
		let processed_book = self.run(&ctx, book)?;
		serde_json::to_writer(stdout(), &processed_book)?;
		Ok(())
	}
}

impl Preprocessor for RustvizPlugin {
	fn name(&self) -> &str {
		"rustviz"
	}

	// 0.5 changed the return type from `bool` to `Result<bool>` so
	// preprocessors can fail cleanly during the renderer-compat
	// probe — we don't have a failure mode here, so just wrap.
	fn supports_renderer(&self, renderer: &str) -> mdbook_preprocessor::errors::Result<bool> {
		Ok(renderer != "not-supported")
	}

	fn run(&self, ctx: &PreprocessorContext, mut book: Book) -> Result<Book, Error> {
		let assets_dir = ctx.root.join(&ctx.config.book.src).join("examples");
		fs::create_dir_all(&assets_dir)?;
		let mut ex_counter = 0;
		let cfg = ctx
			.config
			.get::<Cfg>(&format!("preprocessor.{}", self.name()))?
			.unwrap_or_default();
		let telemetry = Telemetry::from_cfg(&cfg);
		// figure_id -> snippet, written for the analysis (re-rendering a
		// figure from its id) only when telemetry is on.
		let mut manifest = serde_json::Map::new();

		let mut result = Ok(());
		book.for_each_chapter_mut(|chapter| {
			if result.is_ok() {
				result = process_code_blocks(
					chapter,
					&cfg,
					telemetry.as_ref(),
					&mut manifest,
					&assets_dir,
					&mut ex_counter,
				)
				.map(|s| chapter.content = s);
			}
		});
		result?;

		if telemetry.is_some() {
			let json = serde_json::json!({ "rv_version": RV_VERSION, "figures": manifest });
			if let Err(e) = fs::write(assets_dir.join("rv-figures.json"), format!("{:#}\n", json)) {
				warn!("error writing the figure manifest: {}", e);
			}
		}

		Ok(book)
	}
}

fn html_escape(s: &str) -> String {
	s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Unpadded base64url (RFC 4648 section 5) of `bytes`. The playground's
/// decoder (`playground/frontend/src/linkCode.ts`) must stay in sync.
fn base64url(bytes: &[u8]) -> String {
	const ALPHABET: &[u8; 64] =
		b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
	let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
	for chunk in bytes.chunks(3) {
		let n = (chunk[0] as u32) << 16
			| (*chunk.get(1).unwrap_or(&0) as u32) << 8
			| *chunk.get(2).unwrap_or(&0) as u32;
		for i in 0..=chunk.len() {
			out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
		}
	}
	out
}

/// Each figure can have a link, a key, both or neither. All the
/// drawings in the chapter use the same key and renderer palette.
struct FigureControls<'a> {
	playground_url: &'a str,
	css: Option<String>,
}

impl FigureControls<'_> {
	fn button(&mut self, timeline: &str) -> &'static str {
		if !timeline.contains("data-rv-kind=") {
			return "";
		}
		// The panels are separate documents. Give the inline samples
		// the very same stylesheet, including all five palettes.
		if self.css.is_none() {
			let Some((css, _)) = timeline
				.split_once("<style><![CDATA[")
				.and_then(|(_, rest)| rest.split_once("]]></style>"))
			else {
				warn!("Missing RustViz stylesheet, omitting the drawing key");
				return "";
			};
			self.css = Some(css.to_owned());
		}
		key::BUTTON.trim()
	}

	fn row(&mut self, timeline: &str, code: &str) -> String {
		let button = self.button(timeline);
		let link = playground_link(self.playground_url, code);
		if button.is_empty() && link.is_empty() {
			return String::new();
		}
		format!(r#"<div class="rv-playground-row">{button}{link}</div>"#)
	}

	fn append_key(self, chapter: &mut String) {
		if let Some(css) = self.css {
			// Keep the definitions out of mdBook's search index. theme.js
			// mounts just one copy even in the combined print document.
			let styles = key::CSS;
			let key = key::POPOVER;
			chapter.push_str(&format!(
				"\n\n<style>\n{css}\n{styles}\n</style>\n<script type=\"text/html\" class=\"rv-key-template\">{key}</script>\n"
			));
		}
	}
}

/// Encode the original source verbatim. An empty URL disables just the link.
fn playground_link(playground_url: &str, code: &str) -> String {
	// A bare #code= opens the default example. Preserve every byte
	// of a nonempty program, including an all-whitespace block.
	if playground_url.is_empty() || code.is_empty() {
		return String::new();
	}
	format!(
		"<a class=\"rv-playground-link\" href=\"{}#code={}\" target=\"_blank\" rel=\"noopener\" \
		style=\"color: inherit; opacity: 0.75\">Open in Playground &#8599;</a>",
		html_attr_escape(playground_url),
		base64url(code.as_bytes())
	)
}

fn html_attr_escape(s: &str) -> String {
	html_escape(s).replace('"', "&quot;")
}

/// The `width="Npx"` of an SVG's root element.
fn svg_width(svg: &str) -> Option<u32> {
	let root = &svg[svg.find("<svg")?..];
	let root = &root[..root.find('>')?];
	let at = root.find(" width=\"")? + 8;
	root[at..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

// The counter is a position, shared by successive builds. Give the
// chapter and both assets the same identity. Include both checked
// strings so changing the drawing alone also changes the code URL.
// NUL is impossible in either XML document.
fn pair_version(code: &str, timeline: &str) -> String {
	use sha2::{Digest, Sha256};
	let mut digest = Sha256::new();
	digest.update(code.as_bytes());
	digest.update([0]);
	digest.update(timeline.as_bytes());
	format!("{:x}", digest.finalize())
}

fn stamp(svg: &str, version: &str) -> String {
	svg.replacen("<svg ", &format!("<svg data-rv-version=\"{version}\" "), 1)
}

/// The figure: the code panel and the timeline side by side. The timeline
/// keeps its full width (it can't be read squeezed), and the code panel's
/// wrapper takes the rest, scrolling sideways when a line is too long
/// (#816). It never gets less than half the row, or its own width when
/// that is less (#1212): a timeline about as wide as the content column
/// left it ~30px, with the code scrolled out of view. When both don't
/// fit, the whole figure scrolls sideways instead. Let the wrapper
/// grow and keep both SVGs at their natural scale for row alignment.
fn figure_div(id_attr: &str, height: i32, root: &str, dir: &str, version: &str, code_width: Option<u32>) -> String {
	let floor = code_width.map_or("50%".to_owned(), |w| format!("min(50%, {w}px)"));
	format!(
		r#"<div class="flex-container vis_block rv-figure"{id_attr}
      style="position:relative; display: flex; flex-direction: row; justify-content: flex-start; flex-wrap: nowrap; flex-shrink: 0; overflow-x: auto; overflow-y: hidden; height: {height}px">
      <noscript>Turn on JavaScript to open the two RustViz panels.</noscript>
      <template class="rv-pair" data-rv-version="{version}">
      <div style="flex: 1 1 auto; min-width: {floor}; overflow-x: auto; overflow-y: hidden">
      <object type="image/svg+xml" class="{dir} code_panel" data="{root}examples/{dir}/vis_code.svg?rv={version}" style="display: block">RustViz couldn’t load the code panel.</object>
      </div>
      <object type="image/svg+xml" class="{dir} tl_panel" data="{root}examples/{dir}/vis_timeline.svg?rv={version}" style="width: auto; flex-grow: 0; flex-shrink: 0" onmouseenter="helpers('{dir}')">RustViz couldn’t load the timeline.</object>
      </template>
      </div>"#
	)
}

// Keep diagnostics on a single raw HTML line. A blank line in
// Markdown can end an HTML block and interpret the remainder as
// Markdown (even changing an arrow in a compiler diagnostic).
fn diagnostic(title: &str, detail: &str) -> String {
	let text = html_escape(detail).replace('\n', "&#10;").replace('\r', "&#13;");
	format!("<div><b>{title}</b><pre>{text}</pre></div>")
}

fn page_notes(notes: &[String]) -> String {
	notes
		.iter()
		.map(|note| {
			format!(
				"<div class=\"rv-note\" style=\"overflow-wrap: anywhere\">{}</div>\n",
				rustviz_lib::note_html(note)
			)
		})
		.collect()
}

fn rustviz_handler(
	code_string: &str,
	source: (&Path, usize),
	a_dir: &Path,
	root: &str,
	ex_counter: u32,
	controls: &mut FigureControls<'_>,
	figure_id: Option<&str>,
) -> String {
	let example_dir_str = format!("example-{ex_counter}");
	let example_dir = a_dir.join(&example_dir_str);
	match Rustviz::new(code_string) {
		Ok(rv) => {
			for (row, why) in rv.internal_errors().iter().chain(rv.author_warnings()) {
				eprintln!("rustviz: {}:{}: {why}", source.0.display(), source.1 + row);
			}
			let code = rv.code_panel_string();
			let timeline = rv.timeline_panel_string();
			let version = pair_version(&code, &timeline);
			let panels = fs::create_dir_all(&example_dir)
				.and_then(|()| fs::write(example_dir.join("vis_code.svg"), stamp(&code, &version)))
				.and_then(|()| fs::write(example_dir.join("vis_timeline.svg"), stamp(&timeline, &version)));
			if let Err(e) = panels {
				warn!("example {ex_counter} failed to write both panels: {e}");
				return diagnostic("Error writing visualization", &e.to_string());
			}

			info!("successfully created visualization for example {}", ex_counter);
			// Only with telemetry on: names the figure in usage events.
			let id_attr = figure_id
				.map(|id| format!(" data-rv-figure-id=\"{}\"", id))
				.unwrap_or_default();
			let visualization_div =
				figure_div(&id_attr, rv.height(), root, &example_dir_str, &version, svg_width(&code));

			format!(
				"{}{}{}",
				page_notes(rv.notes()),
				visualization_div,
				controls.row(&timeline, code_string)
			)
		}
		Err(e) => {
			warn!("example {} failed: {}", ex_counter, e);
			warn!("example code {}", code_string);
			diagnostic("Error generating visualization", &e.to_string())
		}
	}
}

fn process_code_blocks(
	chapter: &Chapter,
	cfg: &Cfg,
	telemetry: Option<&Telemetry>,
	manifest: &mut serde_json::Map<String, serde_json::Value>,
	assets_dir: &Path,
	ex_counter: &mut u32,
) -> Result<String, Error> {
	// mdBook renders this chapter relative to its own directory.
	// The combined print page reuses the markup at the book root.
	let root: String = chapter
		.path
		.as_deref()
		.and_then(Path::parent)
		.into_iter()
		.flat_map(Path::components)
		.filter(|c| matches!(c, std::path::Component::Normal(_)))
		.map(|_| "../")
		.collect();
	let mut controls = FigureControls { playground_url: &cfg.playground_url, css: None };
	// Extend into the gutters only with room for the figure, sidebar
	// and page padding. Keep the buttons outside the scrolling figure.
	let mut buf = format!(
		r#"<style>
.rv-figure {{ background: var(--rv-bg); }}
.rv-playground-row {{ display: flex; gap: 8px; flex-wrap: wrap; align-items: center; margin-top: .3em; font-size: .85em; }}
.rv-playground-link {{ margin-inline-start: auto; }}
.rv-figure:not(.rv-ready) + .rv-playground-row .rv-key-open {{ display: none; }}
@media screen and (min-width: 1249px) {{ .rv-figure, .rv-playground-row {{ margin-inline: -75px; }} }}
/* On paper, fit both panels together without shrinking the key. */
@media print {{
  .rv-figure {{ height: auto !important; align-items: flex-start; }}
  .rv-figure > div, .rv-figure > object {{ min-width: 0 !important; flex: 0 1 auto !important; }}
  .rv-figure object {{ max-width: 100%; }}
  body:not(:has(.rv-ready + .rv-playground-row .rv-key-open)) .rv-key {{ display: none; }}
}}
</style>
{}
{}

"#,
		helpers_script(),
		telemetry.map_or("", |t| t.script.as_str())
	);
	replace_fences(&chapter.content, &cfg.code_block, &mut buf, |code, line| {
		let fid = telemetry.map(|_| figure_id(code));
		if let Some(id) = &fid {
			manifest.insert(id.clone(), code.into());
		}
		let html = rustviz_handler(
			code,
			(
				chapter.source_path.as_deref().or(chapter.path.as_deref()).unwrap_or_else(|| Path::new(&chapter.name)),
				line,
			),
			assets_dir,
			&root,
			*ex_counter,
			&mut controls,
			fid.as_deref(),
		);
		*ex_counter += 1;
		html
	})?;
	controls.append_key(&mut buf);
	Ok(buf)
}

// A fence can be empty. Quoting, indentation and CRLF can all
// split one program into several text events, of any storage kind.
// Only the closing event authorises rendering, once per fence.
fn replace_fences(
	chapter: &str,
	keyword: &str,
	buf: &mut String,
	mut render: impl FnMut(&str, usize) -> String,
) -> Result<(), Error> {
	use pulldown_cmark::{CodeBlockKind::Fenced, Event, Tag, TagEnd};
	let mut parser = mdbook_markdown::new_cmark_parser(chapter, &Default::default()).into_offset_iter();
	let newlines: Vec<_> = chapter.match_indices('\n').map(|(i, _)| i).collect();
	let mut events = Vec::new();
	while let Some((event, span)) = parser.next() {
		if !matches!(&event, Event::Start(Tag::CodeBlock(Fenced(info))) if info.as_ref() == keyword) {
			events.push(event);
			continue;
		}
		let mut code = String::new();
		loop {
			match parser.next().map(|(event, _)| event) {
				Some(Event::Text(s)) => code.push_str(&s),
				Some(Event::End(TagEnd::CodeBlock)) => break,
				_ => return Err(Error::msg("RustViz could not read the complete code block")),
			}
		}
		events.push(Event::Start(Tag::Paragraph));
		let line = newlines.partition_point(|&i| i < span.start) + 1;
		events.push(Event::Html(render(&code, line).into()));
		events.push(Event::End(TagEnd::Paragraph));
	}
	pulldown_cmark_to_cmark::cmark(events.into_iter(), buf)?;
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::cfg::DEFAULT_PLAYGROUND_URL;

	#[test]
	fn each_fence_supplies_one_complete_source_including_whitespace() {
		let mut seen = Vec::new();
		let mut result = String::new();
		replace_fences(
			concat!(
				"```rv\r\nfn a(){}\r\nfn b(){}\r\n```\r\n\r\n",
				"> ```rv\n> fn c(){\n>   let s=\"x  \n> y\";\n> }\n> ```\n\n",
				"  ```rv\n  fn d(){}\n  // comment \t\n  ```\n\n",
				"```rv\n```\n\nFollowing paragraph\n\n",
				"```rust\nfn skip(){}\n```\n\n",
				"~~~rv\nfn last(){}\n~~~\n"
			),
			"rv",
			&mut result,
			|s, line| {
				assert_eq!(line, [1, 6, 13, 18, 27][seen.len()]);
				seen.push(s.to_owned());
				"<div>rendered</div>".into()
			},
		)
		.unwrap();
		assert_eq!(
			seen,
			[
				"fn a(){}\nfn b(){}\n",
				"fn c(){\n  let s=\"x  \ny\";\n}\n",
				"fn d(){}\n// comment \t\n",
				"",
				"fn last(){}\n"
			]
		);
		assert_eq!(result.matches("<div>rendered</div>").count(), seen.len());
		assert!(result.contains("Following paragraph"));
		assert!(result.contains("fn skip(){}"));
	}

	#[test]
	fn code_in_the_diagnostic_is_never_interpreted_as_markdown() {
		let d = diagnostic("A diagnostic", "first\n\n--> `<T>`\n");
		assert_eq!(
			d,
			"<div><b>A diagnostic</b><pre>first&#10;&#10;--&gt; `&lt;T&gt;`&#10;</pre></div>"
		);
	}

	#[test]
	fn base64url_matches_known_vectors() {
		assert_eq!(base64url(b""), "");
		assert_eq!(base64url(b"a"), "YQ");
		assert_eq!(base64url(b"ab"), "YWI");
		assert_eq!(base64url(b"abc"), "YWJj");
		// bytes that are `+` and `/` in standard base64
		assert_eq!(base64url(&[0xfb, 0xff, 0xbf]), "-_-_");
		assert_eq!(base64url("héllo".as_bytes()), "aMOpbGxv");
	}

	#[test]
	fn one_revision_names_both_assets_and_their_exact_contents() {
		let code = "<svg data-rv-panel=\"code\"><text>&amp;</text></svg>";
		let timeline = "<svg data-rv-panel=\"timeline\"></svg>";
		let rev = pair_version(code, timeline);
		assert_ne!(rev, pair_version(code, "other drawing"));
		assert_ne!(rev, pair_version("other code", timeline));
		assert_ne!(pair_version("ab", "c"), pair_version("a", "bc"));
		let stamp_attr = format!(" data-rv-version=\"{rev}\"");
		for panel in [code, timeline] {
			let asset = stamp(panel, &rev);
			assert!(asset.starts_with(&format!("<svg{stamp_attr} ")));
			assert_eq!(asset.replacen(&stamp_attr, "", 1), panel);
		}
		let div = figure_div("", 100, "../", "example-1", &rev, None);
		assert!(div.contains(&format!("<template class=\"rv-pair\"{stamp_attr}>")));
		assert_eq!(div.matches(&format!("?rv={rev}")).count(), 2);
	}

	#[test]
	fn code_panel_keeps_a_floor_next_to_a_wide_timeline() {
		// #1212: the code panel's wrapper gets at least half the row (or
		// its own width), and the figure scrolls when both don't fit.
		let svg = "<svg width=\"715px\" height=\"455px\" xmlns=\"http://www.w3.org/2000/svg\">";
		assert_eq!(svg_width(svg), Some(715));
		let div = figure_div("", 455, "../", "example-0", "abc", svg_width(svg));
		assert!(div.contains("min-width: min(50%, 715px)"), "{}", div);
		for panel in ["code", "timeline"] {
			assert!(div.contains(&format!("data=\"../examples/example-0/vis_{panel}.svg?rv=abc\"")));
		}
		assert!(!div.contains("min-width: 0;"), "{}", div);
		assert!(
			div.contains("flex-shrink: 0; overflow-x: auto; overflow-y: hidden; height: 455px"),
			"{}",
			div
		);
		assert!(figure_div("", 1, "", "e", "abc", None).contains("min-width: 50%"));
	}

	#[test]
	fn figures_share_the_key_and_their_actual_panel_styles() {
		let mut controls = FigureControls { playground_url: "", css: None };
		let mut chapter = String::new();
		assert!(controls.row("<svg/>", "").is_empty());
		assert!(controls.row(r#"<svg><g data-rv-kind="line"/></svg>"#, "").is_empty());
		let timeline = r#"<svg><style><![CDATA[.label { font-weight: bold; }]]></style><g data-rv-kind="build"/></svg>"#;
		for _ in 0..2 {
			let row = controls.row(timeline, "fn f() {}");
			assert!(row.contains(r#"popovertarget="rv-drawing-key""#));
			assert!(!row.contains("rv-playground-link"));
			chapter.push_str(&row);
		}
		assert!(controls.row("<svg/>", "").is_empty());
		controls.append_key(&mut chapter);
		assert_eq!(chapter.matches(key::POPOVER).count(), 1);
		assert_eq!(chapter.matches(".label { font-weight: bold; }").count(), 1);
		assert_eq!(chapter.matches(key::CSS).count(), 1);
	}

	#[test]
	fn a_page_without_marks_keeps_the_link_but_has_no_key() {
		let mut controls = FigureControls { playground_url: DEFAULT_PLAYGROUND_URL, css: None };
		let mut chapter = controls.row("<svg/>", "fn hello() {}");
		controls.append_key(&mut chapter);
		assert!(chapter.contains("rv-playground-link"));
		assert!(!chapter.contains("rv-key"));
	}

	#[test]
	fn link_encodes_source_verbatim() {
		let code = "// rustviz: hide\nlet s = \"h\\\"é\";\n";
		let html = playground_link("https://example.org/pg/", code);
		let expect = format!("href=\"https://example.org/pg/#code={}\"", base64url(code.as_bytes()));
		assert!(html.contains(&expect), "{}", html);
		assert!(html.contains("class=\"rv-playground-link\""));
		assert!(html.contains("rel=\"noopener\""));
	}

	#[test]
	fn a_link_needs_both_a_destination_and_some_source() {
		assert_eq!(playground_link("", "fn main() {}"), "");
		assert_eq!(playground_link("https://example.org/", ""), "");
		assert!(playground_link("https://example.org/", " \n").contains("#code=IAo\""));
	}

	#[test]
	fn notices_are_plain_text_and_silent_omissions_stay_silent() {
		assert!(page_notes(&[]).is_empty());
		let s = page_notes(&["Skipped <T> & x".to_owned(), "Outside `path::<T>`".to_owned()]);
		assert!(s.contains("<code dir=\"auto\">path::&lt;T&gt;</code>"));
		assert!(s.contains("Skipped &lt;T&gt; &amp; x</div>"), "{}", s);
		assert_eq!(s.matches("class=\"rv-note\"").count(), 2);
	}

	#[test]
	fn pages_carry_the_theme_sync() {
		let s = helpers_script();
		assert!(s.contains("function helpers("));
		// every mdBook theme is passed on to the panels
		for t in ["'light'", "'rust'", "'coal'", "'navy'", "'ayu'"] {
			assert!(s.contains(t), "{}", t);
		}
		assert!(s.contains("setAttribute('data-rv-theme', theme)"));
		assert!(!s.contains("</script>\n</script>"));
		assert!(!THEME_JS.contains("</script"));
	}

	#[test]
	fn telemetry_is_off_by_default() {
		let cfg = Cfg::default();
		assert_eq!(cfg.telemetry_endpoint, "");
		assert_eq!(cfg.telemetry_consent, "opt-in");
		assert!(cfg.telemetry_respect_privacy_signals);
		assert!(Telemetry::from_cfg(&cfg).is_none());
		// the default page carries no trace of it
		assert!(!helpers_script().contains("rvTelemetry ="));
		assert!(!helpers_script().contains("RV_TELEMETRY_CONFIG"));
	}

	#[test]
	fn telemetry_config_is_injected_when_set() {
		let t: toml::value::Table = toml::from_str(
			"telemetry-endpoint = \"https://events.example.org\"\n\
			 telemetry-consent = \"notice\"\n\
			 telemetry-privacy-url = \"https://example.org/privacy/</script>\"\n\
			 telemetry-surface = \"tutorial\"",
		).unwrap();
		let cfg = Cfg::try_from(t).unwrap();
		let s = Telemetry::from_cfg(&cfg).unwrap().script;
		assert!(s.contains("\"endpoint\":\"https://events.example.org\""), "{}", s);
		assert!(s.contains("\"consent\":\"notice\""));
		assert!(s.contains("\"surface\":\"tutorial\""));
		assert!(s.contains(&format!("\"rvVersion\":\"{}\"", RV_VERSION)));
		assert!(s.contains("window.rvTelemetry = {"));
		// the URL's `</script>` can't close the config's script element
		assert_eq!(s.matches("</script>").count(), 2, "{}", s);
		// an unknown consent mode falls back to opt-in
		let t: toml::value::Table = toml::from_str(
			"telemetry-endpoint = \"https://e.example\"\ntelemetry-consent = \"yes\"").unwrap();
		let s = Telemetry::from_cfg(&Cfg::try_from(t).unwrap()).unwrap().script;
		assert!(s.contains("\"consent\":\"opt-in\""));
	}

	#[test]
	fn telemetry_privacy_signals_are_respected_unless_turned_off() {
		let t: toml::value::Table = toml::from_str("telemetry-endpoint = \"https://e.example\"").unwrap();
		let s = Telemetry::from_cfg(&Cfg::try_from(t).unwrap()).unwrap().script;
		assert!(!s.contains("respectPrivacySignals\""), "default: the client's own default (respect) applies");
		let t: toml::value::Table = toml::from_str(
			"telemetry-endpoint = \"https://e.example\"\ntelemetry-respect-privacy-signals = false").unwrap();
		let cfg = Cfg::try_from(t).unwrap();
		assert!(!cfg.telemetry_respect_privacy_signals);
		let s = Telemetry::from_cfg(&cfg).unwrap().script;
		assert!(s.contains("\"respectPrivacySignals\":false"), "{}", s);
	}

	#[test]
	fn figure_ids_follow_the_shared_formula() {
		let id = figure_id("fn main() {}\n");
		assert_eq!(id.len(), 16);
		assert!(id.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
		assert_ne!(id, figure_id("fn main() { }\n"));
		// `printf 'abc\n2.1.0' | shasum -a 256` = fd7e25f9ee13a174…
		if RV_VERSION == "2.1.0" {
			assert_eq!(figure_id("abc"), "fd7e25f9ee13a174");
		}
	}

	#[test]
	fn cfg_defaults_and_override() {
		assert_eq!(Cfg::default().playground_url, DEFAULT_PLAYGROUND_URL);
		let t: toml::value::Table = toml::from_str("playground-url = \"\"").unwrap();
		assert_eq!(Cfg::try_from(t).unwrap().playground_url, "");
	}
}
