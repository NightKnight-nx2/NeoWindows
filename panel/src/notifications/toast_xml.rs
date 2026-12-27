//! NeoWindows: the few things read out of a stored WhatsApp toast. No XML
//! library: the payload's shape is WhatsApp's own and small.

/// What a toast offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub texts: Vec<String>,
    /// What a click on it sends back to the app.
    pub launch: String,
    /// What its quick reply sends back, and the name of the box.
    pub reply: Option<(String, String)>,
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';').filter(|e| *e < 12) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => name.strip_prefix("#x").map(|h| u32::from_str_radix(h, 16).ok()).unwrap_or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok())).and_then(char::from_u32),
        };
        match c {
            Some(c) => out.push(c),
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

/// The opening tags of `name` elements, each with what follows it.
fn tags<'a>(xml: &'a str, name: &str) -> impl Iterator<Item = (&'a str, &'a str)> {
    let open = format!("<{name}");
    let parts: Vec<&str> = xml.split(open.as_str()).skip(1).filter(|p| p.starts_with([' ', '>', '/'])).collect();
    parts.into_iter().filter_map(|p| p.split_once('>'))
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let key = format!(" {name}=\"");
    let tag = format!(" {}", tag.trim_start());
    let from = tag.find(&key)? + key.len();
    let len = tag[from..].find('"')?;
    Some(unescape(&tag[from..from + len]))
}

pub fn parse(xml: &str) -> Option<Toast> {
    let launch = attr(tags(xml, "toast").next()?.0, "launch")?;
    let texts = tags(xml, "text").map(|(_, after)| unescape(after.split('<').next().unwrap_or(""))).collect();
    let reply = tags(xml, "action").find_map(|(t, _)| Some((attr(t, "arguments")?, attr(t, "hint-inputId")?)));
    Some(Toast { texts, launch, reply })
}

/// Whether the toast is the one the island shows as `title` and `body`: a
/// reply must never go to another chat.
pub fn is_of(t: &Toast, title: &str, body: &str) -> bool {
    let first = |s: &str| s.lines().next().unwrap_or("").trim().to_string();
    t.texts.first().map(|s| s.trim()) == Some(title.trim()) && t.texts.get(1).map(|s| first(s)).unwrap_or_default() == first(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_whatsapp_toast() {
        let x = r#"<?xml version="1.0"?><toast launch="action=Click&amp;key=a"><visual><binding><text>Ali &amp; Veli</text><text>selam</text></binding></visual><actions><input id="box" type="text"/><action content="Gönder" arguments="action=Click&amp;key=a" hint-inputId="box"/><action content="Sessiz" arguments="x"/></actions></toast>"#;
        let t = parse(x).unwrap();
        assert_eq!((t.launch.as_str(), t.texts.len()), ("action=Click&key=a", 2));
        assert_eq!(t.reply, Some(("action=Click&key=a".into(), "box".into())));
        assert!(is_of(&t, "Ali & Veli", "selam") && !is_of(&t, "Ali", "selam"));
    }
}
