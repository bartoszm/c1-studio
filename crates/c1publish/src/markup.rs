//! The pages as markup, and the three documents made of them. A page is written once: the
//! online zine, the print file and the booklet put the same markup in their own frames,
//! and set its sizes (`--u`, a hundredth of a spread's width: the editor's `cqw`) each its
//! own way.

use std::fmt::Write;

use c1projects::publish::{Face, Item, MmRect, Page, PageSize, Publication, Role, Sheet};

use crate::pictures::Made;

/// The words every page is set in, and where each kind goes.
const PAGES_CSS: &str = include_str!("assets/pages.css");
const ZINE_CSS: &str = include_str!("assets/zine.css");
const ZINE_JS: &str = include_str!("assets/zine.js");

/// `text` as the content of an element or of a quoted attribute.
pub(crate) fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// A length in millimetres, as CSS writes it.
fn mm(v: f64) -> String {
    let text = format!("{v:.3}");
    format!("{}mm", text.trim_end_matches('0').trim_end_matches('.'))
}

/// A share of the page, in percent.
fn pct(v: f64, of: f64) -> String {
    format!("{:.4}%", v / of * 100.0)
}

fn place(r: &MmRect, size: &PageSize, height: bool) -> String {
    let mut style =
        format!("left:{};top:{};width:{}", pct(r.x, size.width), pct(r.y, size.height), pct(r.w, size.width));
    if height {
        let _ = write!(style, ";height:{}", pct(r.h, size.height));
    }
    style
}

/// The page number `index` (from 0) as a section; `lazy` has its pictures load only when
/// shown (for a screen that shows one spread at a time, never for print).
pub(crate) fn page(index: usize, page: &Page, size: &PageSize, made: &Made, lazy: bool) -> String {
    let mut out = format!("<section class=\"pg\" data-i=\"{index}\">");
    for item in &page.items {
        match item {
            Item::Photo { rect, key, window, aspect } => {
                let Some(file) = made.of(key, window, *aspect) else { continue };
                let load = if lazy { " loading=\"lazy\"" } else { "" };
                let _ = write!(out, "<img src=\"{file}\" alt=\"\"{load} style=\"{}\">", place(rect, size, true));
            }
            Item::Text { rect, text, role: Role::Caption, number } => {
                let badge = number.map_or_else(String::new, |n| format!("<i class=\"num\">{n}</i>"));
                let _ = write!(
                    out,
                    "<div class=\"cap\" style=\"{}\">{badge}<span class=\"text\">{}</span></div>",
                    place(rect, size, false),
                    esc(text)
                );
            }
            Item::Text { rect, text, role: Role::Folio, .. } => {
                let side = if rect.x + rect.w / 2.0 < size.width / 2.0 { "l" } else { "r" };
                let _ =
                    write!(out, "<i class=\"folio {side}\" style=\"{}\">{}</i>", place(rect, size, true), esc(text));
            }
            Item::Text { rect, text, .. } => {
                let _ = write!(
                    out,
                    "<div class=\"words\" style=\"{}\"><span>{}</span></div>",
                    place(rect, size, true),
                    esc(text)
                );
            }
        }
    }
    out.push_str("</section>");
    out
}

/// A page with nothing on it, for the blank side of a sheet.
const BLANK: &str = "<section class=\"pg\"></section>";

/// The pages of a sheet's side, side by side.
fn face(face: Face, pages: &[String]) -> String {
    let at = |i: &Option<usize>| i.and_then(|i| pages.get(i)).map_or(BLANK, String::as_str);
    match face {
        Face::One(i) => at(&Some(i)).to_owned(),
        Face::Two([left, right]) => format!("{}{}", at(&left), at(&right)),
    }
}

fn head(publication: &Publication, style: &str) -> String {
    let title = if publication.title.is_empty() { "Untitled" } else { &publication.title };
    format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n<style>\n{PAGES_CSS}{style}</style>\n</head>\n",
        esc(title)
    )
}

/// The online zine: a spread at a time, scaled to fit the window.
pub(crate) fn zine(publication: &Publication, pages: &[String], spreads: &[Sheet]) -> String {
    let size = &publication.page;
    let ratio = size.width / size.height;
    let binding = match publication.binding {
        c1projects::publish::Binding::Right => "right",
        c1projects::publish::Binding::Left => "left",
    };
    let mut out = head(publication, ZINE_CSS);
    let _ = write!(
        out,
        "<body data-pages=\"{}\" data-binding=\"{binding}\" style=\"--two:{:.5};--one:{ratio:.5}\">\n<div id=\"stage\">\n",
        pages.len(),
        2.0 * ratio
    );
    for sheet in spreads {
        let _ = writeln!(out, "<div class=\"sp\">{}</div>", face(sheet.front, pages));
    }
    out.push_str("</div>\n<div id=\"bar\"><button id=\"prev\" aria-label=\"Previous\">\u{2039}</button><span id=\"count\"></span><button id=\"next\" aria-label=\"Next\">\u{203a}</button></div>\n");
    let _ = write!(out, "<script>\n{ZINE_JS}</script>\n</body>\n</html>\n");
    out
}

/// What sets the pages at the trim size, in millimetres, on paper and on the screen.
fn paper(size: &PageSize, across: usize) -> String {
    format!(
        "@page {{ size: {} {}; margin: 0; }}\nhtml, body {{ margin: 0; }}\n.pg {{ --u: {}; --least: 0px; --box: 0px; width: {}; height: {}; }}\n@media screen {{ body {{ background: #55514c; padding: 16px 0; }} .pg {{ box-shadow: 0 4px 16px #0006; }} }}\n",
        mm(size.width * across as f64),
        mm(size.height),
        mm(size.width * 2.0 / 100.0),
        mm(size.width),
        mm(size.height)
    )
}

/// One page to a sheet of paper the size of the page.
pub(crate) fn print(publication: &Publication, pages: &[String]) -> String {
    let style = format!(
        "{}.pg {{ break-after: page; page-break-after: always; }}\n.pg:last-child {{ break-after: auto; page-break-after: auto; }}\n@media screen {{ .pg {{ margin: 0 auto 16px; }} }}\n",
        paper(&publication.page, 1)
    );
    let mut out = head(publication, &style);
    out.push_str("<body>\n");
    for page in pages {
        let _ = writeln!(out, "{page}");
    }
    out.push_str("</body>\n</html>\n");
    out
}

/// The sheets of a stapled booklet, each side of each sheet one page of paper twice the
/// width of a page.
pub(crate) fn booklet(publication: &Publication, pages: &[String], sheets: &[Sheet]) -> String {
    let size = &publication.page;
    let style = format!(
        "{}.side {{ display: flex; width: {}; height: {}; break-after: page; page-break-after: always; }}\n.side:last-child {{ break-after: auto; page-break-after: auto; }}\n.note {{ font: 14px \"Segoe UI\", system-ui, sans-serif; color: #eee; text-align: center; margin: 0 0 16px; }}\n@media screen {{ .side {{ margin: 0 auto 16px; width: {}; }} }}\n@media print {{ .note {{ display: none; }} }}\n",
        paper(size, 2),
        mm(size.width * 2.0),
        mm(size.height),
        mm(size.width * 2.0),
    );
    let mut out = head(publication, &style);
    out.push_str("<body>\n<p class=\"note\">Print double-sided, flipping on the short edge, at 100% scale. Then fold the sheets together and staple them in the middle.</p>\n");
    for sheet in sheets {
        for side in std::iter::once(sheet.front).chain(sheet.back) {
            let _ = writeln!(out, "<div class=\"side\">{}</div>", face(side, pages));
        }
    }
    out.push_str("</body>\n</html>\n");
    out
}
