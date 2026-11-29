//! Chuyển HTML/XHTML thành các khối văn bản (đủ tốt cho chương sách EPUB),
//! không phụ thuộc parser HTML đầy đủ vì XHTML trong EPUB thường không chuẩn.

use crate::text::clean;

#[derive(Debug, Clone)]
pub struct Block {
    pub text: String,
    /// Some(1..=6) nếu là tiêu đề h1..h6.
    pub heading: Option<u8>,
}

#[derive(Debug, Default)]
pub struct HtmlDoc {
    pub title: Option<String>,
    pub blocks: Vec<Block>,
}

const BLOCK_TAGS: &[&str] = &[
    "p",
    "div",
    "br",
    "li",
    "ul",
    "ol",
    "blockquote",
    "section",
    "article",
    "tr",
    "table",
    "pre",
    "hr",
    "dt",
    "dd",
    "figcaption",
    "header",
    "footer",
    "aside",
    "body",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
];
const SKIP_TAGS: &[&str] = &["script", "style", "head", "svg", "math", "nav"];

pub fn parse(html: &str) -> HtmlDoc {
    let mut doc = HtmlDoc::default();
    let mut cur = String::new();
    let mut heading: Option<u8> = None;
    let mut skip_depth = 0usize;
    let mut in_title = false;
    let mut title_buf = String::new();

    let flush = |cur: &mut String, heading: Option<u8>, doc: &mut HtmlDoc| {
        let t = clean(&decode_entities(cur));
        if !t.is_empty() {
            doc.blocks.push(Block { text: t, heading });
        }
        cur.clear();
    };

    let bytes = html.as_bytes();
    let mut i = 0;
    while i < html.len() {
        if bytes[i] == b'<' {
            // Comment / CDATA / doctype
            if html[i..].starts_with("<!--") {
                i = html[i..].find("-->").map(|e| i + e + 3).unwrap_or(html.len());
                continue;
            }
            let Some(end_rel) = html[i..].find('>') else { break };
            let tag_src = &html[i + 1..i + end_rel];
            i += end_rel + 1;
            if tag_src.starts_with('!') || tag_src.starts_with('?') {
                continue;
            }
            let closing = tag_src.starts_with('/');
            let name: String = tag_src
                .trim_start_matches('/')
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == ':')
                .collect::<String>()
                .to_ascii_lowercase();
            let name = name.rsplit(':').next().unwrap_or("").to_string();
            let self_closing = tag_src.ends_with('/');

            if name == "title" {
                in_title = !closing;
                if closing && doc.title.is_none() {
                    let t = clean(&decode_entities(&title_buf));
                    if !t.is_empty() {
                        doc.title = Some(t);
                    }
                }
                continue;
            }
            if SKIP_TAGS.contains(&name.as_str()) && !self_closing {
                if closing {
                    skip_depth = skip_depth.saturating_sub(1);
                } else {
                    skip_depth += 1;
                }
                continue;
            }
            if skip_depth > 0 {
                continue;
            }
            if name == "img" {
                // Giữ chữ thay thế nếu ảnh mang nội dung (vd chữ cái đầu chương dạng ảnh).
                if let Some(alt) = attr(tag_src, "alt") {
                    if alt.chars().count() == 1 {
                        cur.push_str(&alt);
                    }
                }
                continue;
            }
            if BLOCK_TAGS.contains(&name.as_str()) {
                flush(&mut cur, heading, &mut doc);
                if let Some(level) = name.strip_prefix('h').and_then(|n| n.parse::<u8>().ok()) {
                    heading = if closing || self_closing { None } else { Some(level) };
                }
            } else if name == "td" || name == "th" {
                cur.push(' ');
            }
            continue;
        }
        // Văn bản
        let next = html[i..].find('<').map(|n| i + n).unwrap_or(html.len());
        let chunk = &html[i..next];
        if in_title {
            title_buf.push_str(chunk);
        } else if skip_depth == 0 {
            cur.push_str(chunk);
        }
        i = next;
    }
    flush(&mut cur, heading, &mut doc);
    doc
}

fn attr(tag_src: &str, name: &str) -> Option<String> {
    let lower = tag_src.to_ascii_lowercase();
    let pos = lower.find(&format!("{name}="))?;
    let rest = &tag_src[pos + name.len() + 1..];
    let quote = rest.chars().next()?;
    if quote == '"' || quote == '\'' {
        let end = rest[1..].find(quote)?;
        Some(decode_entities(&rest[1..1 + end]))
    } else {
        Some(rest.split_whitespace().next()?.to_string())
    }
}

pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        let Some(semi) = rest.bytes().take(12).position(|b| b == b';') else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..semi];
        let decoded = if let Some(num) = ent.strip_prefix('#') {
            let code =
                if let Some(hex) = num.strip_prefix(['x', 'X']) { u32::from_str_radix(hex, 16).ok() } else { num.parse().ok() };
            code.and_then(char::from_u32).map(|c| c.to_string())
        } else {
            named_entity(ent).map(|s| s.to_string())
        };
        match decoded {
            Some(d) => {
                out.push_str(&d);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn named_entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => " ",
        "mdash" => "—",
        "ndash" => "–",
        "hellip" => "…",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "laquo" => "«",
        "raquo" => "»",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "shy" => "",
        "middot" => "·",
        "bull" => "•",
        "deg" => "°",
        "eacute" => "é",
        "egrave" => "è",
        "agrave" => "à",
        "ccedil" => "ç",
        "uuml" => "ü",
        "ouml" => "ö",
        "auml" => "ä",
        "szlig" => "ß",
        "times" => "×",
        "thinsp" | "ensp" | "emsp" => " ",
        "zwnj" | "zwj" => "",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn basic() {
        let d = parse("<html><head><title>T &amp; U</title><style>p{}</style></head><body><h1>Chapter 1</h1><p>Hello <b>world</b>&nbsp;&#8212; ok</p><p>Two</p></body></html>");
        assert_eq!(d.title.as_deref(), Some("T & U"));
        assert_eq!(d.blocks.len(), 3);
        assert_eq!(d.blocks[0].heading, Some(1));
        assert_eq!(d.blocks[1].text, "Hello world — ok");
    }

    #[test]
    fn entities_near_multibyte_text() {
        assert_eq!(decode_entities("a & «bé» &amp; ñandú » x"), "a & «bé» & ñandú » x");
        assert_eq!(decode_entities("&»»»»»»»»»»»»»»"), "&»»»»»»»»»»»»»»");
    }
}
