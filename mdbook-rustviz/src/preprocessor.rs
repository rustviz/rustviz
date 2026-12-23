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
use mdbook_preprocessor::book::{Book, BookItem, Chapter};
use mdbook_preprocessor::errors::Error;
use mdbook_preprocessor::{Preprocessor, PreprocessorContext};

use crate::Result;
use crate::cfg::Cfg;

use core::str;
use std::path::{Path, PathBuf};
use std::fs;
use rustviz_lib::Rustviz;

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

pub struct RustvizPlugin {
	src_dir: PathBuf
}

impl RustvizPlugin {
	pub fn new(path: &Path) -> RustvizPlugin {
		
		RustvizPlugin {
			src_dir: PathBuf::from(path).join("src"),
		}
	}

	pub fn handle_preprocessing(&self) -> Result {
		use std::io::{stdin, stdout};
		use semver::{Version, VersionReq};

		// Wire format is JSON: `[PreprocessorContext, Book]` — see
		// mdbook-driver/src/builtin_preprocessors/cmd.rs for the
		// matching `serde_json::to_writer(writer, &(ctx, book))`.
		let (ctx, book): (PreprocessorContext, Book) =
			serde_json::from_reader(stdin())?;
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
	fn name(&self) -> &str { "rustviz" }

	// 0.5 changed the return type from `bool` to `Result<bool>` so
	// preprocessors can fail cleanly during the renderer-compat
	// probe — we don't have a failure mode here, so just wrap.
	fn supports_renderer(&self, renderer: &str) -> mdbook_preprocessor::errors::Result<bool> {
		Ok(renderer != "not-supported")
	}


	fn run(&self, ctx: &PreprocessorContext, mut book: Book) -> Result<Book, Error> {
		use std::fs;
		let assets_dir = self.src_dir.join("examples");
		// (It is there already from the second build on.)
		if let Err(err) = fs::create_dir_all(&assets_dir) {
			error!("can't create {}, where the figures go: {}", assets_dir.display(), err);
		}

		let mut ex_counter :u32 = 0;
		
		// 0.5 dropped the `get_preprocessor` shortcut. `Config::get`
		// is now generic and serde-deserializes the value, taking a
		// dotted key path like `preprocessor.<name>`. Same end
		// result, just routed through serde directly.
		let cfg: Cfg = match ctx.config.get::<Cfg>(&format!("preprocessor.{}", self.name())) {
			Ok(Some(c)) => c,
			Ok(None) => Cfg::default(),
			Err(e) => {
				error!("{}", e);
				Cfg::default()
			}
		};

		let telemetry = Telemetry::from_cfg(&cfg);
		// figure_id -> snippet, written for the analysis (re-rendering a
		// figure from its id) only when telemetry is on.
		let mut manifest = serde_json::Map::new();

		book.for_each_mut(|item| {
			    if let BookItem::Chapter(chapter) = item {
				    let _ = process_code_blocks(chapter, &cfg, telemetry.as_ref(), &mut manifest, &assets_dir, &mut ex_counter).map(|s| {
					                                              chapter.content = s;
					                                              trace!("chapter '{}' processed", &chapter.name);
				                                              })
				                                              .map_err(|err| {
					                                              error!("chapter '{}' is left as it was, without figures: {}", chapter.name, err);
				                                              });
			    }
		    });

		if telemetry.is_some() {
			let json = serde_json::json!({ "rv_version": RV_VERSION, "figures": manifest });
			if let Err(e) = fs::write(assets_dir.join("rv-figures.json"), format!("{:#}\n", json)) {
				warn!("error writing the figure manifest: {}", e);
			}
		}

		// could add some callbacks here to delete the examples directory - not necessary though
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

/// Right-aligned small "Open in Playground" link placed under a figure;
/// empty when `playground_url` is empty (links disabled). `code` is the
/// figure's source exactly as written in the block.
fn playground_link(playground_url: &str, code: &str) -> String {
	if playground_url.is_empty() {
		return String::new();
	}
	format!(
		"\n<div class=\"rv-playground-row\" style=\"text-align: right; margin: 0.3em calc(-1 * var(--rv-room, 0px)) 0 0; font-size: 0.85em\">\
		<a class=\"rv-playground-link\" href=\"{}#code={}\" target=\"_blank\" rel=\"noopener\" \
		style=\"color: inherit; opacity: 0.75\">Open in Playground &#8599;</a></div>",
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

/// The figure: the code panel and the timeline side by side. The timeline
/// keeps its full width (it can't be read squeezed), and the code panel's
/// wrapper takes the rest, scrolling sideways when a line is too long
/// (#816). It never gets less than half the row, or its own width when
/// that is less (#1212): a timeline about as wide as the content column
/// left it ~30px, with the code scrolled out of view. When both don't
/// fit, the whole figure scrolls sideways instead.
///
/// It is as wide as the text's column, and wider by `--rv-room` on each side
/// where the page has the room (theme.js).
///
/// `to_root` leads from the chapter's page to the book's root (`../` for each
/// folder), where `examples/` is.
fn figure_div(id_attr: &str, figure: &Figure, to_root: &str, dir: &str) -> String {
	let Figure { height, code_width, name } = figure;
	let floor = code_width.map_or("50%".to_owned(), |w| format!("min(50%, {}px)", w));
	let name = html_attr_escape(name);
	// (`min-height`: a scroll bar takes room of its own, not the last line's.
	// `tabindex`: nothing in a panel can be reached by keyboard yet.)
	format!("<div class=\"flex-container vis_block\"{id_attr} role=\"group\" aria-label=\"RustViz figure\" \
		style=\"position: relative; margin: 0 calc(-1 * var(--rv-room, 0px)); display: flex; flex-direction: row; justify-content: flex-start; flex-wrap: nowrap; flex-shrink: 0; overflow-x: auto; overflow-y: hidden; min-height: {height}px\">\
		<div role=\"group\" aria-label=\"Rust code\" style=\"flex: 1 1 auto; min-width: {floor}; overflow-x: auto; overflow-y: hidden\">\
		<object type=\"image/svg+xml\" class=\"{dir} code_panel\" data=\"{to_root}examples/{dir}/vis_code.svg\" tabindex=\"-1\" style=\"display: block; min-width: 100%\"></object>\
		</div>\
		<object type=\"image/svg+xml\" class=\"{dir} tl_panel\" data=\"{to_root}examples/{dir}/vis_timeline.svg\" tabindex=\"-1\" role=\"img\" aria-label=\"{name}\" style=\"width: auto; flex-grow: 0; flex-shrink: 0\" onmouseenter=\"helpers('{dir}')\"></object>\
		</div>")
}

/// What the page has to know of a figure.
struct Figure<'a> {
	height: i32,
	code_width: Option<u32>,
	name: &'a str,
}

/// `../` for each folder the chapter at `path` is in.
fn to_root(path: Option<&Path>) -> String {
	"../".repeat(path.and_then(Path::parent).map_or(0, |dir| dir.components().count()))
}

/// The figure of `code_string`, or why there is none, as HTML.
fn rustviz_handler(code_string: &str, a_dir: &PathBuf, to_root: &str, ex_counter: u32, playground_url: &str, figure_id: Option<&str>) -> String{
	// create new example directory: src/assets/example-x/
	let example_dir_str = format!("example-{}", ex_counter);
	let example_dir = a_dir.join(example_dir_str.clone());

	if let Err(err) = fs::create_dir(example_dir.clone()){
		info!("Error creating example directory: {}", err);
	}  

  match Rustviz::new(code_string) {
    Ok(rv) => {
      // write strings to file
      match fs::write(example_dir.join("vis_code.svg"), rv.code_panel_string()) {
        Ok(_) => {}
        Err(e) => warn!("error writing code panel to file {:#?}", e)
      }

      match fs::write(example_dir.join("vis_timeline.svg"), rv.timeline_panel_string()) {
        Ok(_)  => {}
        Err(e) => warn!("error writing timeline panel to file {:#?}", e)
      }

      info!("successfully created visualization for example {}", ex_counter);
      // Only with telemetry on: names the figure in usage events.
      let id_attr = figure_id.map(|id| format!(" data-rv-figure-id=\"{}\"", id)).unwrap_or_default();
      let visualization_div = figure_div(&id_attr, &Figure { height: rv.height(), code_width: svg_width(&rv.code_panel_string()), name: rv.description() }, to_root, &example_dir_str);
    
      let notes: String = rv.notes().iter()
        .map(|n| format!("\n<p class=\"rv-note\"><b>Note:</b> {}</p>", html_escape(n))).collect();
      format!("{}{}{}", visualization_div, notes, playground_link(playground_url, code_string))
    }
    Err(e) =>{
      warn!("example {} failed: {}", ex_counter, e);
      warn!("example code {}", code_string);
      // The message is multi-line rustc output full of `<`/`>` (generics,
      // `&str`), so escape it and keep its layout. (Its line ends as
      // entities: `process_code_blocks` puts the HTML on one line.)
      format!(
        "<p><b>Error generating visualization</b></p>\n<pre style=\"overflow-x: auto\">{}</pre>",
        html_escape(&e.to_string()).replace('\n', "&#10;")
      )
    }
  }
}

fn process_code_blocks(
chapter: &Chapter,
cfg: &Cfg,
telemetry: Option<&Telemetry>,
manifest: &mut serde_json::Map<String, serde_json::Value>,
assets_dir: &PathBuf,
// pulldown-cmark-to-cmark 11+ widened its error type from
// `std::fmt::Error` to its own enum (so it can surface things like
// "wrote bad reference link" alongside formatter failures). Switch
// the return type accordingly; the caller already prints it via
// `Display`.
ex_counter: &mut u32) -> Result<String, pulldown_cmark_to_cmark::Error> {

	// pulldown-cmark 0.10+ split end-tags into a separate `TagEnd`
	// enum (start-tags carry data like the code-block language;
	// end-tags don't need it). We don't have to re-check the
	// language at the close: `program` says that we're inside an
	// `rv` block.
	use pulldown_cmark::{CodeBlockKind, Event, Tag, TagEnd};
	use pulldown_cmark_to_cmark::cmark;

	// The program of the `rv` block we are in, as far as it has come: inside a
	// list or a quote every line is a text event of its own.
	let mut program: Option<String> = None;
	let to_root = to_root(chapter.path.as_deref());
	let mut buf = format!(
		"{}\n{}",
		helpers_script(),
		telemetry.map_or("", |t| t.script.as_str())
	); // inject the helpers script (and, if configured, telemetry) directly into the page
	// The curly_quotes setting is left at false so that people can
	// set it in book.toml (mdBook will apply the setting when it
	// parses our output). It is important to use new_cmark_parser so
	// that we parse things like tables consistently with mdBook.
	// Use mdbook-markdown's parser so we stay in lockstep with the
	// pulldown-cmark feature flags mdbook itself enables (tables,
	// footnotes, strikethrough, etc.) — drift here would parse a
	// chapter differently than the renderer that ultimately sees
	// our output. `MarkdownOptions::default()` mirrors mdbook 0.5's
	// own defaults (smart-punctuation, definition-lists, admonitions
	// all on); the prior `false` arg is gone in the 0.5 API.
	let parser = mdbook_markdown::new_cmark_parser(
		&chapter.content,
		&mdbook_markdown::MarkdownOptions::default(),
	);
	let events = parser.flat_map(|e| {
		match (&e, &mut program) {
			(Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(mark))), None) if **mark == *cfg.code_block => {
				program = Some(String::new());
				vec![]
			}
			(Event::Text(text), Some(code)) => {
				code.push_str(text);
				vec![]
			}
			(Event::End(TagEnd::CodeBlock), Some(_)) => {
				let code = program.take().unwrap_or_default();
				if code.trim().is_empty() {
					error!("chapter '{}': an empty `{}` block has no figure", chapter.name, cfg.code_block);
					return vec![];
				}
				let fid = telemetry.map(|_| figure_id(&code));
				if let Some(id) = &fid {
					manifest.insert(id.clone(), code.as_str().into());
				}
				let res = rustviz_handler(&code, assets_dir, &to_root, *ex_counter, &cfg.playground_url, fid.as_deref());
				*ex_counter += 1;
				// On one line: an empty one would end the block of HTML, and
				// in a list each needs its indent. (As a paragraph: after an
				// `HtmlBlock` no empty line is written, and the next paragraph
				// would belong to it.)
				vec![Event::Start(Tag::Paragraph), Event::Html(res.replace('\n', " ").into()), Event::End(TagEnd::Paragraph)]
			}
			_ => vec![e],
		}
	});
	cmark(events, &mut buf).map(|_| buf)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::cfg::DEFAULT_PLAYGROUND_URL;

	/// The marks of a book's figure have their texts. Runs the installed
	/// plugin, like rustviz-lib's tests.
	#[test]
	fn a_book_gets_figures_with_texts() {
		std::env::set_var("RV_RUNNER", "local");
		let dir = std::env::temp_dir().join(format!("mdbook-rustviz-{}", std::process::id()));
		fs::create_dir_all(&dir).unwrap();
		let html = rustviz_handler(MOVED, &dir, "", 0, "", None);
		let timeline = fs::read_to_string(dir.join("example-0/vis_timeline.svg"));
		let code = fs::read_to_string(dir.join("example-0/vis_code.svg"));
		fs::remove_dir_all(&dir).unwrap();
		let timeline = timeline.unwrap_or_else(|e| panic!("{e}: {html}"));
		assert!(rustviz_lib::mark_text(&timeline, "s>t@L4:arrow:move").is_some(), "{timeline}");
		// Both panels are the plugin's, whole and unchanged.
		let plugin = Rustviz::new(MOVED).unwrap();
		assert_eq!(timeline, plugin.timeline_panel_string());
		assert_eq!(code.unwrap(), plugin.code_panel_string());
	}

	/// What a figure leaves out is said under it, once.
	#[test]
	fn a_figure_of_async_code_has_a_note_under_it() {
		std::env::set_var("RV_RUNNER", "local");
		let dir = std::env::temp_dir().join(format!("mdbook-rustviz-note-{}", std::process::id()));
		fs::create_dir_all(&dir).unwrap();
		let html = rustviz_handler("async fn len(s: String) -> usize {\n    s.len()\n}\nfn main() {\n    drop(len(String::from(\"a\")));\n}\n", &dir, "", 0, "", None);
		fs::remove_dir_all(&dir).unwrap();
		let note = "<p class=\"rv-note\"><b>Note:</b> RustViz doesn't draw what happens inside async code.</p>";
		assert!(html.contains("vis_timeline.svg") && html.ends_with(note), "{html}");
	}

	/// A note under a figure is text, whatever is in it.
	#[cfg(unix)]
	#[test]
	fn a_note_under_a_figure_is_escaped() {
		// (Other programs still reach the real cargo: see the script.)
		let fake = concat!(env!("CARGO_MANIFEST_DIR"), "/../rustviz-lib/tests/fixtures/a_note");
		std::env::set_var("PATH", format!("{fake}:{}", std::env::var("PATH").unwrap()));
		std::env::set_var("RV_RUNNER", "local");
		let dir = std::env::temp_dir().join(format!("mdbook-rustviz-escaped-{}", std::process::id()));
		fs::create_dir_all(&dir).unwrap();
		let html = rustviz_handler("// a note\nfn main() {}\n", &dir, "", 0, "", None);
		fs::remove_dir_all(&dir).unwrap();
		assert!(html.contains("vis_timeline.svg") && html.ends_with("<p class=\"rv-note\"><b>Note:</b> RustViz left out &lt;this&gt;</p>"), "{html}");
	}

	/// The chapter `content` at `path` as mdBook will show it, and the
	/// timelines of its figures.
	fn chapter(name: &str, path: &str, content: &str) -> (String, Vec<String>) {
		std::env::set_var("RV_RUNNER", "local");
		let dir = std::env::temp_dir().join(format!("mdbook-rustviz-{name}-{}", std::process::id()));
		fs::create_dir_all(&dir).unwrap();
		let mut figures = 0;
		let chapter = Chapter::new(name, content.into(), path, vec![]);
		let out = process_code_blocks(&chapter, &Cfg::default(), None, &mut Default::default(), &dir, &mut figures).unwrap();
		let timelines = (0..figures).map(|n| fs::read_to_string(dir.join(format!("example-{n}/vis_timeline.svg"))).unwrap_or_default()).collect();
		fs::remove_dir_all(&dir).unwrap();
		// (Without the scripts at the top.)
		let out = &out[out.rfind("</script>").unwrap() + 9..];
		let mut html = String::new();
		pulldown_cmark::html::push_html(&mut html, mdbook_markdown::new_cmark_parser(out, &Default::default()));
		(html, timelines)
	}

	const MOVED: &str = "fn main() {\n    let s = String::from(\"a\");\n\n    let t = s;\n    println!(\"{t}\");\n}\n";

	/// `MOVED` in a block whose lines start with `first`, then `then`.
	fn block(first: &str, then: &str) -> String {
		let all = format!("```rv\n{MOVED}```\n");
		all.lines().enumerate().map(|(i, l)| format!("{}{l}\n", if i == 0 { first } else { then })).collect()
	}

	#[test]
	fn a_program_in_a_list_or_a_quote_is_drawn_whole() {
		for (name, first, then, inside) in [("plain", "", "", ""), ("list", "- ", "  ", "<li>"), ("quote", "> ", "> ", "<blockquote>"), ("both", "> 1. ", ">    ", "<li>")] {
			let (html, timelines) = chapter(name, "a.md", &format!("{}\nAfter `it`.\n", block(first, then)));
			assert_eq!(timelines.len(), 1, "{name}: {html}");
			assert!(rustviz_lib::mark_text(&timelines[0], "s>t@L4:arrow:move").is_some(), "{name}: {html}");
			assert!(html.contains(&format!("#code={}\"", base64url(MOVED.as_bytes()))), "{name}: the link has another program: {html}");
			let figure = html.find("<object").unwrap();
			assert!(html[..figure].contains(inside), "{name}: {html}");
			assert!(!html.contains("let t") && html.contains("After <code>it</code>."), "{name}: loose text: {html}");
			assert!(!html.contains("&lt;div") && !html.contains("&lt;object"), "{name}: the figure is shown as text: {html}");
		}
	}

	#[test]
	fn an_empty_block_takes_nothing_with_it() {
		for (name, empty) in [("empty", "```rv\n```\n"), ("blank", "```rv\n\n```\n")] {
			let (html, timelines) = chapter(name, "a.md", &format!("Before.\n\n{empty}\nA paragraph.\n\n```rust\nlet kept = 1;\n```\n\n{}", block("", "")));
			assert_eq!(timelines.len(), 1, "{html}");
			assert!(html.contains("<p>A paragraph.</p>") && html.contains("<code class=\"language-rust\">let kept = 1;"), "{html}");
			assert!(!html.contains("Error generating"), "{html}");
		}
	}

	/// rustc's message has empty lines: they don't end the HTML.
	#[test]
	fn an_error_stays_in_its_box() {
		for (first, then) in [("", ""), ("- ", "  ")] {
			let block = block(first, then).replace("let t = s;", "let t = s; drop(s);");
			let (html, _) = chapter("error", "a.md", &format!("{block}\nAfter `it`.\n"));
			assert!(html.contains("After <code>it</code>."), "{html}");
			let (_, rest) = html.split_once("<pre style=\"overflow-x: auto\">").unwrap_or_else(|| panic!("{html}"));
			let (shown, _) = rest.split_once("</pre>").unwrap();
			assert!(shown.contains("error[E0382]") && shown.contains("rustc --explain E0382"), "{html}");
			assert!(!shown.contains("<p>") && !shown.contains("<code"), "{html}");
		}
	}

	/// The figure sticks out of the text's column only as far as there is room,
	/// and scrolls there, whole; it has a name, and Tab doesn't stop on its panels.
	#[test]
	fn a_figure_keeps_to_its_column_and_has_a_name() {
		let (html, _) = chapter("column", "a.md", &block("", ""));
		assert!(!html.contains("-75px") && html.contains("margin: 0 calc(-1 * var(--rv-room, 0px))"), "{html}");
		assert!(THEME_JS.contains("--rv-room"));
		let figure = html.split_once("<div class=\"flex-container vis_block\"").unwrap().1;
		let style = figure.split_once("style=\"").unwrap().1.split_once('"').unwrap().0;
		assert!(style.contains("overflow-x: auto") && style.contains("min-height: ") && !style.contains("; height: "), "{style}");
		// (Both boxes can scroll; then Tab stops there, and says at what.)
		assert_eq!(figure.matches("role=\"group\" aria-label=\"").count(), 2, "{html}");
		assert_eq!(html.matches("<object").count(), html.matches("tabindex=\"-1\"").count(), "{html}");
		assert!(html.contains("aria-label=\"Timeline of ownership and borrowing for the variables s and t, beside 6 lines of Rust code.\""), "{html}");
	}

	#[test]
	fn a_book_opened_from_disk_says_what_is_missing() {
		assert!(THEME_JS.contains("location.protocol === 'file:'") && THEME_JS.contains("rv-from-disk"));
	}

	/// A chapter's figures are where its page finds them.
	#[test]
	fn figures_are_found_from_a_folder() {
		for (path, to) in [("a.md", ""), ("ch01/sub.md", "../"), ("ch01/deep/README.md", "../../")] {
			let (html, _) = chapter(&path.replace('/', "-"), path, &block("", ""));
			for panel in ["vis_code", "vis_timeline"] {
				assert!(html.contains(&format!("data=\"{to}examples/example-0/{panel}.svg\"")), "{path}: {html}");
			}
		}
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
	fn code_panel_keeps_a_floor_next_to_a_wide_timeline() {
		// #1212: the code panel's wrapper gets at least half the row (or
		// its own width), and the figure scrolls when both don't fit.
		let svg = "<svg width=\"715px\" height=\"455px\" xmlns=\"http://www.w3.org/2000/svg\">";
		assert_eq!(svg_width(svg), Some(715));
		let div = figure_div("", &Figure { height: 455, code_width: svg_width(svg), name: "" }, "", "example-0");
		assert!(div.contains("min-width: min(50%, 715px)"), "{}", div);
		assert!(!div.contains("min-width: 0;"), "{}", div);
		assert!(div.contains("flex-shrink: 0; overflow-x: auto; overflow-y: hidden; min-height: 455px"), "{}", div);
		assert!(figure_div("", &Figure { height: 1, code_width: None, name: "" }, "", "e").contains("min-width: 50%"));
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
	fn empty_url_disables_link() {
		assert_eq!(playground_link("", "fn main() {}"), "");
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
