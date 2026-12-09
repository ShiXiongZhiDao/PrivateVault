#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::collections::HashSet;

use ammonia::{Builder, UrlRelative};
use vault_security::{Result, VaultError};
use zeroize::Zeroizing;

pub fn sanitize_epub_html(input: &str) -> Zeroizing<String> {
    let input = sanitize_style_blocks(input);
    let cleaned = Builder::default()
        .add_tags(&["link", "style"])
        .add_tag_attributes("link", &["rel", "href"])
        .rm_clean_content_tags(&["style"])
        .url_schemes(HashSet::new())
        .url_relative(UrlRelative::Custom(Box::new(relative_url)))
        .link_rel(None)
        .clean(&input)
        .to_string();
    Zeroizing::new(cleaned)
}

fn sanitize_style_blocks(input: &str) -> Zeroizing<String> {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = find_style_start(rest) {
        let Some(open_end) = rest[start..].find('>') else {
            output.push_str(&rest[..start]);
            return Zeroizing::new(output);
        };
        let content_start = start + open_end + 1;
        let Some(close_start) = rest[content_start..].to_ascii_lowercase().find("</style>") else {
            output.push_str(&rest[..start]);
            return Zeroizing::new(output);
        };
        let close_start = content_start + close_start;
        if let Ok(css) = sanitize_epub_css(&rest[content_start..close_start]) {
            output.push_str(&rest[..start]);
            output.push_str(&rest[start..content_start]);
            output.push_str(css.as_str());
            output.push_str("</style>");
        }
        rest = &rest[close_start + 8..];
    }
    output.push_str(rest);
    Zeroizing::new(output)
}

fn find_style_start(input: &str) -> Option<usize> {
    let lower = input.to_ascii_lowercase();
    let mut offset = 0usize;
    while let Some(relative) = lower[offset..].find("<style") {
        let start = offset + relative;
        let next = lower.as_bytes().get(start + 6).copied();
        if next.is_none_or(|value| value == b'>' || value.is_ascii_whitespace()) {
            return Some(start);
        }
        offset = start + 6;
    }
    None
}

pub fn sanitize_epub_css(input: &str) -> Result<Zeroizing<String>> {
    let mut css = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("/*") {
        css.push_str(&rest[..start]);
        let Some(end) = rest[start + 2..].find("*/") else {
            return Err(VaultError::ManagerUnsupported);
        };
        rest = &rest[start + 2 + end + 2..];
    }
    css.push_str(rest);
    if css
        .chars()
        .any(|value| value.is_control() && !value.is_whitespace())
        || css.contains('\\')
    {
        return Err(VaultError::ManagerUnsupported);
    }
    let lower = css.to_ascii_lowercase();
    if [
        "@import",
        "expression(",
        "behavior:",
        "-moz-binding",
        "javascript:",
        "vbscript:",
        "data:",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
    {
        return Err(VaultError::ManagerUnsupported);
    }
    for url in css_urls(&css)? {
        if is_external_url(&url) {
            return Err(VaultError::ManagerUnsupported);
        }
    }
    Ok(Zeroizing::new(css))
}

fn relative_url(value: &str) -> Option<Cow<'_, str>> {
    let value = value.trim();
    (!value.is_empty() && !is_external_url(value)).then_some(Cow::Borrowed(value))
}

fn is_external_url(value: &str) -> bool {
    let value = value.trim();
    value.starts_with("//")
        || value.contains('\\')
        || value
            .split_once(':')
            .is_some_and(|(scheme, _)| !scheme.is_empty())
}

fn css_urls(css: &str) -> Result<Vec<String>> {
    let lower = css.to_ascii_lowercase();
    let mut urls = Vec::new();
    let mut offset = 0usize;
    while let Some(relative) = lower[offset..].find("url(") {
        let start = offset + relative + 4;
        let Some(end) = lower[start..].find(')') else {
            return Err(VaultError::ManagerUnsupported);
        };
        let value = css[start..start + end].trim();
        let value = value
            .strip_prefix('\'')
            .and_then(|value| value.strip_suffix('\''))
            .or_else(|| {
                value
                    .strip_prefix('"')
                    .and_then(|value| value.strip_suffix('"'))
            })
            .unwrap_or(value)
            .trim();
        urls.push(value.to_owned());
        offset = start + end + 1;
    }
    Ok(urls)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn html_removes_scripts_events_and_external_urls() {
        let cleaned = sanitize_epub_html(
            r#"<p onclick="evil()">safe<script>alert(1)</script></p><img src="https://evil.test/x" onerror="evil()"><img src="images/a.png"><a href="javascript:evil()">link</a><iframe src="https://evil.test"></iframe><link rel="stylesheet" href="../Styles/book.css"><style>body { color: red; }</style><style>a { width: expression(alert(1)); }</style>"#,
        );
        let text = cleaned.as_str();
        assert!(text.contains("safe"));
        assert!(text.contains("images/a.png"));
        assert!(text.contains("../Styles/book.css"));
        assert!(text.contains("color: red"));
        assert!(!text.contains("expression"));
        assert!(!text.contains("script"));
        assert!(!text.contains("onclick"));
        assert!(!text.contains("onerror"));
        assert!(!text.contains("https://"));
        assert!(!text.contains("javascript:"));
        assert!(!text.contains("iframe"));
    }

    #[test]
    fn css_rejects_imports_external_urls_and_expressions() {
        for css in [
            "@import url(https://evil.test/x.css);",
            "a { background: url(//evil.test/x.png); }",
            "a { width: expression(alert(1)); }",
            "a { behavior: url(x.htc); }",
            r"a { background: u\72l(https://evil.test/x); }",
        ] {
            assert!(sanitize_epub_css(css).is_err());
        }
        let cleaned =
            sanitize_epub_css("a { color: red; background: url(../images/a.png); }").unwrap();
        assert!(cleaned.contains("../images/a.png"));
    }
}
