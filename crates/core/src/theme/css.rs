//! Safety rules for the optional style sheet in a theme pack (plan §4.8,
//! brief §4): style rules only, nothing loaded from outside the pack.
//!
//! The check is deliberately strict and simple. Anything it cannot be sure of
//! is refused, with a plain reason for each problem:
//! - `url(...)` must name a file inside the pack (no address, no `..`);
//! - `@import`, `expression(`, `javascript:`, `behavior:`, `-moz-binding`,
//!   `image-set(` and `src(` are refused (they load or run things);
//! - backslashes are refused, because CSS escapes could spell any of the above;
//! - `<` is refused, so the sheet can never close the `<style>` element it lives in;
//! - `!important` is refused, so a pack can never hide the focus ring (CONTRIBUTING.md rule 8).

/// Largest style sheet a pack may carry.
pub const MAX_CSS_BYTES: usize = 32 * 1024;

/// Checks a pack style sheet. `pack_files` are the paths inside the pack that
/// `url()` may name. Returns every problem found.
pub fn check_css(css: &str, pack_files: &[&str]) -> Result<(), Vec<String>> {
    let mut p = Vec::new();
    if css.len() > MAX_CSS_BYTES {
        p.push(format!("the style sheet is larger than {} KB", MAX_CSS_BYTES / 1024));
        return Err(p);
    }
    if css.contains('\\') {
        p.push("the style sheet may not use backslash escapes".into());
    }
    if css.contains('<') {
        p.push("the style sheet may not contain \"<\"".into());
    }
    if css.matches("/*").count() != css.matches("*/").count() {
        p.push("the style sheet has a comment that is never closed".into());
    }
    // Comments separate tokens in CSS, so a comment becomes a space.
    let text = strip_comments(css, " ").to_ascii_lowercase();
    // Also look with comments removed outright, in case anything ever joins
    // the pieces (`@im/**/port`): refusing a harmless sheet costs nothing.
    let squeezed = strip_comments(css, "").to_ascii_lowercase();

    for (needle, why) in [
        ("@import", "may not import other style sheets"),
        ("expression(", "may not use expression()"),
        ("javascript:", "may not contain javascript:"),
        ("vbscript:", "may not contain vbscript:"),
        ("behavior:", "may not use behavior"),
        ("-moz-binding", "may not use -moz-binding"),
        ("image-set(", "may not use image-set(); use url() with a file in the pack"),
        ("!important", "may not use !important (it could hide the focus outline)"),
    ] {
        if text.contains(needle) || squeezed.contains(needle) {
            p.push(format!("the style sheet {why}"));
        }
    }
    if has_function(&text, "src") || has_function(&squeezed, "src") {
        p.push("the style sheet may not use src(); use url() with a file in the pack".into());
    }

    for version in [&text, &squeezed] {
        let mut rest = version.as_str();
        while let Some(at) = find_function(rest, "url") {
            let after = &rest[at + 4..];
            let Some(end) = after.find(')') else {
                p.push("a url( is never closed".into());
                break;
            };
            let target = after[..end].trim().trim_matches(|c| c == '"' || c == '\'').trim();
            if !is_pack_file(target, pack_files) {
                p.push(format!("url({target}) is not a file in this theme pack"));
            }
            rest = &after[end + 1..];
        }
    }
    let mut seen = std::collections::HashSet::new();
    p.retain(|problem| seen.insert(problem.clone()));

    if p.is_empty() { Ok(()) } else { Err(p) }
}

fn strip_comments(css: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        out.push_str(replacement);
        match rest[start + 2..].find("*/") {
            Some(end) => rest = &rest[start + 2 + end + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// Position of `name(` where `name` is a whole identifier.
fn find_function(text: &str, name: &str) -> Option<usize> {
    let pattern = format!("{name}(");
    let mut from = 0;
    while let Some(i) = text[from..].find(&pattern) {
        let at = from + i;
        let before = text[..at].chars().next_back();
        if !before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            return Some(at);
        }
        from = at + pattern.len();
    }
    None
}

fn has_function(text: &str, name: &str) -> bool {
    find_function(text, name).is_some()
}

/// A relative path that exists in the pack. Pack paths are already checked
/// (lower case, no `..`), so an exact match is enough.
fn is_pack_file(target: &str, pack_files: &[&str]) -> bool {
    let target = target.strip_prefix("./").unwrap_or(target);
    !target.is_empty() && pack_files.iter().any(|f| f.eq_ignore_ascii_case(target))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: &[&str] = &["wallpapers/hills.jpg", "icons/star.png"];

    #[test]
    fn plain_rules_and_pack_urls_pass() {
        let css = r#"
            /* A friendly comment */
            .living_room { background-image: url("wallpapers/hills.jpg"); }
            .badge { background: url(./icons/star.png) no-repeat; }
            .clock { letter-spacing: 0.02em; }
        "#;
        assert_eq!(check_css(css, FILES), Ok(()));
    }

    #[test]
    fn malicious_style_sheets_are_refused() {
        let cases = [
            r#"@import url("https://evil.example/x.css");"#,
            r#"@IMPORT "x.css";"#,
            r#"@im/**/port "x.css";"#,
            "a { background: url(https://evil.example/track.png) }",
            "a { background: url('//evil.example/x.png') }",
            "a { background: url(../../secrets.jpg) }",
            "a { background: url(file:///C:/Windows/win.ini) }",
            "a { background: url(data:image/svg+xml;base64,AAAA) }",
            "a { background: URL(wallpapers/other.jpg) }",
            r"a { background: \75rl(https://evil.example) }",
            "a { width: expression(alert(1)) }",
            "a { background: url(javascript:alert(1)) }",
            "a { behavior: url(x.htc) }",
            "a { -moz-binding: url(x.xml#y) }",
            r#"a { background: image-set("https://evil.example/x.png" 1x) }"#,
            r#"a { background: src("https://evil.example/x.png") }"#,
            "</style><script>alert(1)</script>",
            "[data-focused=true] { outline: none !important }",
            "a { color: red } /* never closed",
            "a { background: url(wallpapers/hills.jpg",
        ];
        for css in cases {
            assert!(check_css(css, FILES).is_err(), "should be refused: {css}");
        }
    }

    #[test]
    fn every_problem_is_listed() {
        let problems = check_css("@import 'a.css'; a { background: url(http://x) !important }", FILES).unwrap_err();
        assert_eq!(problems.len(), 3, "{problems:?}");
    }

    #[test]
    fn size_limit() {
        let css = "a{}".repeat(MAX_CSS_BYTES);
        assert!(check_css(&css, FILES).unwrap_err()[0].contains("larger"));
    }

    #[test]
    fn identifiers_ending_in_url_or_src_are_not_functions() {
        assert_eq!(check_css(".my-src { } a { --notsrc: 1 }", FILES), Ok(()));
        assert!(find_function("background:url(x)", "url").is_some());
        assert!(find_function("myurl(x)", "url").is_none());
    }
}
