//! What a person can read of a value that an app keeps in Valkey (D-073): a text, a table made from JSON or
//! from PHP's own format, or neither. PHP's format is only read: no PHP runs and no object is made.

use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Value, json};
use std::fmt;

/// The most rows of one table that the page gets; how many there are is told apart.
pub const MAX_ROWS: usize = 100;

/// How deep a table goes. Deeper values are shown as the text they are.
const MAX_DEPTH: usize = 64;

/// A value as the page draws it.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Text(String),
    Null,
    /// Data that is no text, and how many bytes it has.
    Odd(usize),
    Table(Table),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    /// Rows without names of their own, numbered from 0.
    pub list: bool,
    /// The class of a PHP object.
    pub class: Option<String>,
    /// How many rows there are; `rows` has the first `MAX_ROWS`.
    pub total: usize,
    pub rows: Vec<(String, Node)>,
}

impl Table {
    pub fn get(&self, name: &str) -> Option<&Node> {
        self.rows.iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }
}

impl Node {
    pub fn text(&self) -> Option<&str> {
        if let Node::Text(t) = self { Some(t) } else { None }
    }

    pub fn table(&self) -> Option<&Table> {
        if let Node::Table(t) = self { Some(t) } else { None }
    }

    /// Bytes as a text, if they are one.
    pub fn of(bytes: &[u8]) -> Node {
        plain(bytes, true).map_or(Node::Odd(bytes.len()), Node::Text)
    }

    /// A text is a string, and a table a list of its rows, since the order of JSON's own fields is not kept.
    pub fn json(&self) -> Value {
        match self {
            Node::Text(t) => json!(t),
            Node::Null => Value::Null,
            Node::Odd(bytes) => json!({"odd": bytes}),
            Node::Table(t) => json!({
                "list": t.list, "class": t.class, "total": t.total,
                "rows": t.rows.iter().map(|(k, v)| json!([k, v.json()])).collect::<Vec<_>>(),
            }),
        }
    }
}

/// How a value is written, for the page's Details.
#[derive(Debug, Clone, PartialEq)]
pub enum Format {
    Number,
    Text,
    Json,
    Php,
    /// PHP's own format, around a text.
    PhpText,
    /// PHP's own format, of an object of this class.
    PhpObject(String),
    Odd,
}

impl Format {
    pub fn name(&self) -> &'static str {
        match self {
            Format::Number => "number",
            Format::Text => "text",
            Format::Json => "json",
            Format::Php | Format::PhpObject(_) => "php",
            Format::PhpText => "php text",
            Format::Odd => "odd",
        }
    }

    pub fn class(&self) -> Option<&str> {
        if let Format::PhpObject(class) = self { Some(class) } else { None }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Readable {
    pub node: Node,
    pub format: Format,
}

/// What `bytes` say. `whole` is false when they are only the beginning of the value.
pub fn read(bytes: &[u8], whole: bool) -> Readable {
    if whole && is_number(bytes) {
        return Readable { node: Node::Text(String::from_utf8_lossy(bytes).into_owned()), format: Format::Number };
    }
    if let Some((text, all)) = php_text(bytes, whole) {
        // Laravel puts a session in a text of its own: PHP's format or JSON, inside PHP's format.
        let inside = table(text, all).map(|(node, _)| Readable { node, format: Format::Php });
        return inside.unwrap_or_else(|| match plain(text, all) {
            Some(t) => Readable { node: Node::Text(t), format: Format::PhpText },
            None => Readable { node: Node::Odd(text.len()), format: Format::Odd },
        });
    }
    if let Some((node, format)) = table(bytes, whole) {
        return Readable { node, format };
    }
    match plain(bytes, whole) {
        Some(t) => Readable { node: Node::Text(t), format: Format::Text },
        None => Readable { node: Node::Odd(bytes.len()), format: Format::Odd },
    }
}

/// PHP's own format or JSON.
fn table(bytes: &[u8], whole: bool) -> Option<(Node, Format)> {
    if let Some(node) = php(bytes, whole) {
        let class = node.table().and_then(|t| t.class.clone());
        return Some((node, class.map_or(Format::Php, Format::PhpObject)));
    }
    let node = Some(bytes).filter(|b| whole && matches!(b.first(), Some(b'{' | b'['))).and_then(json_value)?;
    Some((node, Format::Json))
}

fn is_number(bytes: &[u8]) -> bool {
    let text = std::str::from_utf8(bytes).unwrap_or_default();
    text.len() <= 64
        && text.starts_with(|c: char| c.is_ascii_digit() || c == '-')
        && text.ends_with(|c: char| c.is_ascii_digit())
        && text.parse::<f64>().is_ok()
}

/// The text of `bytes`: UTF-8 without control characters. Of a value that is not `whole`, the last
/// character may be cut.
fn plain(bytes: &[u8], whole: bool) -> Option<String> {
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => t,
        Err(e) if !whole && e.error_len().is_none() => std::str::from_utf8(&bytes[..e.valid_up_to()]).ok()?,
        Err(_) => return None,
    };
    let odd = |c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t');
    (!text.contains(odd)).then(|| text.to_string())
}

/// A name on one line: what is no text in it is `\xNN`.
pub fn name(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.utf8_chunks() {
        for c in chunk.valid().chars() {
            match c {
                '\n' | '\r' | '\t' => out.extend(c.escape_default()),
                _ if c.is_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
                _ => out.push(c),
            }
        }
        out.extend(chunk.invalid().iter().map(|b| format!("\\x{b:02x}")));
    }
    out
}

fn json_value(bytes: &[u8]) -> Option<Node> {
    serde_json::from_slice(bytes).ok()
}

/// JSON with its fields in the order they are written.
impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Node, D::Error> {
        struct Reader;
        impl<'de> Visitor<'de> for Reader {
            type Value = Node;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("JSON")
            }
            fn visit_bool<E>(self, v: bool) -> Result<Node, E> {
                Ok(Node::Text(v.to_string()))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Node, E> {
                Ok(Node::Text(v.to_string()))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Node, E> {
                Ok(Node::Text(v.to_string()))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Node, E> {
                Ok(Node::Text(json!(v).to_string()))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Node, E> {
                Ok(Node::of(v.as_bytes()))
            }
            fn visit_unit<E>(self) -> Result<Node, E> {
                Ok(Node::Null)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut from: A) -> Result<Node, A::Error> {
                let mut table = Table { list: true, ..Table::default() };
                while let Some(v) = from.next_element()? {
                    table.push(table.total.to_string(), v);
                }
                Ok(Node::Table(table))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut from: A) -> Result<Node, A::Error> {
                let mut table = Table::default();
                while let Some((k, v)) = from.next_entry::<String, Node>()? {
                    table.push(name(k.as_bytes()), v);
                }
                Ok(Node::Table(table))
            }
        }
        from.deserialize_any(Reader)
    }
}

impl Table {
    fn push(&mut self, name: String, value: Node) {
        self.total += 1;
        if self.rows.len() < MAX_ROWS {
            self.rows.push((name, value));
        }
    }
}

/// The value that PHP's `serialize` wrote; None if it is not that. Of a value that is not `whole`, what could
/// be read of it.
pub fn php(bytes: &[u8], whole: bool) -> Option<Node> {
    let mut from = Php { bytes, at: 0, whole, cut: false };
    let node = from.value(0)?;
    (from.cut || from.at == bytes.len()).then_some(node)
}

/// The text in `s:5:"…";`, and whether all of it is there.
fn php_text(bytes: &[u8], whole: bool) -> Option<(&[u8], bool)> {
    let mut from = Php { bytes, at: 0, whole, cut: false };
    if from.next()? != b's' {
        return None;
    }
    from.expect(b":")?;
    let text = from.text()?;
    if !from.cut {
        from.expect(b";")?;
    }
    (from.cut || from.at == bytes.len()).then_some((text, !from.cut))
}

/// A reader of PHP's own format. Every method gives None for what is not that format. Where the bytes end
/// before a value that is not `whole` does, `cut` is set, and what was read so far counts.
struct Php<'a> {
    bytes: &'a [u8],
    at: usize,
    whole: bool,
    cut: bool,
}

impl<'a> Php<'a> {
    fn next(&mut self) -> Option<u8> {
        match self.bytes.get(self.at) {
            Some(b) => {
                self.at += 1;
                Some(*b)
            }
            None => {
                self.cut = !self.whole;
                None
            }
        }
    }

    fn expect(&mut self, what: &[u8]) -> Option<()> {
        what.iter().try_for_each(|w| (self.next()? == *w).then_some(()))
    }

    /// What comes before `end`: a number, or another short word.
    fn until(&mut self, end: u8) -> Option<&'a str> {
        let start = self.at;
        while self.at - start <= 64 {
            if self.next()? == end {
                return std::str::from_utf8(&self.bytes[start..self.at - 1]).ok();
            }
        }
        None
    }

    fn number(&mut self, end: u8) -> Option<usize> {
        self.until(end)?.parse().ok()
    }

    /// `5:"hello"`, with any bytes inside.
    fn text(&mut self) -> Option<&'a [u8]> {
        let length = self.number(b':')?;
        self.expect(b"\"")?;
        let rest = &self.bytes[self.at..];
        if rest.len() < length {
            if self.whole {
                return None;
            }
            (self.at, self.cut) = (self.bytes.len(), true);
            return Some(rest);
        }
        self.at += length;
        self.expect(b"\"").or(self.cut.then_some(()))?;
        Some(&rest[..length])
    }

    fn value(&mut self, depth: usize) -> Option<Node> {
        let kind = self.next()?;
        if kind == b'N' {
            return self.expect(b";").map(|()| Node::Null);
        }
        self.expect(b":")?;
        Some(match kind {
            b'b' => Node::Text(if self.until(b';')? == "1" { "true" } else { "false" }.into()),
            b'i' => Node::Text(self.until(b';')?.parse::<i64>().ok()?.to_string()),
            b'd' => {
                let text = self.until(b';')?;
                (text.parse::<f64>().is_ok()).then(|| Node::Text(text.into()))?
            }
            b's' => {
                let text = self.text()?;
                if self.cut {
                    return Some(plain(text, false).map_or(Node::Odd(text.len()), Node::Text));
                }
                self.expect(b";").or(self.cut.then_some(()))?;
                Node::of(text)
            }
            // A value that is in it twice.
            b'r' | b'R' => {
                self.number(b';')?;
                Node::Text("the same as another one here".into())
            }
            // Suit:Hearts
            b'E' => {
                let case = name(self.text()?);
                self.expect(b";").or(self.cut.then_some(()))?;
                Node::Text(case.rsplit('\\').next().unwrap_or(&case).replacen(':', "::", 1))
            }
            b'a' => self.table(depth, None)?,
            b'O' => {
                let class = name(self.text()?);
                self.expect(b":")?;
                self.table(depth, Some(class))?
            }
            // A class that writes itself, in a format of its own.
            b'C' => {
                self.text()?;
                self.expect(b":")?;
                let length = self.number(b':')?;
                self.expect(b"{")?;
                let rest = &self.bytes[self.at..];
                if rest.len() < length && self.whole {
                    return None;
                }
                let body = &rest[..length.min(rest.len())];
                self.at += body.len();
                self.expect(b"}").or(self.cut.then_some(()))?;
                Node::of(body)
            }
            _ => return None,
        })
    }

    /// `2:{` a name and a value, twice, `}`.
    fn table(&mut self, depth: usize, class: Option<String>) -> Option<Node> {
        let total = self.number(b':')?;
        self.expect(b"{")?;
        let mut table = Table { list: class.is_none(), class, ..Table::default() };
        if depth >= MAX_DEPTH {
            return None;
        }
        for i in 0..total {
            let row = self.key().and_then(|(key, number)| {
                table.list &= number == Some(i as i64);
                Some((key, self.value(depth + 1)?))
            });
            match row {
                Some((key, value)) => table.push(key, value),
                None if self.cut => {}
                None => return None,
            }
            if self.cut {
                table.total = total;
                return Some(Node::Table(table));
            }
        }
        self.expect(b"}").or(self.cut.then_some(()))?;
        Some(Node::Table(table))
    }

    /// A row's name, and its number if it is one. Fields that are not public have their class or a `*` in front.
    fn key(&mut self) -> Option<(String, Option<i64>)> {
        let kind = self.next()?;
        self.expect(b":")?;
        match kind {
            b'i' => {
                let n = self.until(b';')?.parse::<i64>().ok()?;
                Some((n.to_string(), Some(n)))
            }
            b's' => {
                let text = self.text()?;
                self.expect(b";")?;
                let own = text.strip_prefix(b"\0").and_then(|t| t.splitn(2, |b| *b == 0).nth(1));
                Some((name(own.unwrap_or(text)), None))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> Node {
        Node::Text(t.into())
    }

    fn rows(node: &Node) -> Vec<(&str, &Node)> {
        node.table().expect("a table").rows.iter().map(|(k, v)| (k.as_str(), v)).collect()
    }

    /// What PHP 8.5's `serialize` writes for an array with each of its types.
    #[test]
    fn phps_own_format_is_a_table() {
        let written =
            b"a:7:{s:4:\"name\";s:9:\"Red shoes\";s:5:\"price\";d:24.5;s:5:\"stock\";b:1;s:5:\"sizes\";a:2:{i:0;\
                        i:38;i:1;i:39;}s:5:\"maker\";a:1:{s:4:\"city\";s:7:\"Bandung\";}s:8:\"discount\";N;i:7;i:-3;}";
        let r = read(written, true);
        assert_eq!(r.format, Format::Php);
        let found = rows(&r.node);
        assert_eq!(found[0], ("name", &text("Red shoes")));
        assert_eq!(found[1], ("price", &text("24.5")));
        assert_eq!(found[2], ("stock", &text("true")));
        assert!(found[3].1.table().unwrap().list && !r.node.table().unwrap().list);
        assert_eq!(rows(found[3].1), [("0", &text("38")), ("1", &text("39"))]);
        assert_eq!(rows(found[4].1), [("city", &text("Bandung"))]);
        assert_eq!((found[5], found[6]), (("discount", &Node::Null), ("7", &text("-3"))));
        assert_eq!(
            Node::Table(Table { list: true, total: 1, rows: vec![("0".into(), Node::Odd(3))], class: None }).json(),
            json!({"list": true, "class": null, "total": 1, "rows": [["0", {"odd": 3}]]})
        );
    }

    /// Objects are read, never made: their class, and their fields without what PHP puts before those that
    /// are not public. As PHP 8.5 writes them.
    #[test]
    fn objects_are_tables_with_a_class() {
        let user =
            b"O:15:\"App\\Models\\User\":4:{s:4:\"name\";s:3:\"Ani\";s:7:\"\0*\0role\";E:15:\"App\\Role:Editor\";\
                     s:23:\"\0App\\Models\\User\0secret\";b:0;s:4:\"self\";r:1;}";
        let r = read(user, true);
        assert_eq!(r.format, Format::PhpObject("App\\Models\\User".into()));
        assert_eq!(
            rows(&r.node),
            [
                ("name", &text("Ani")),
                ("role", &text("Role::Editor")),
                ("secret", &text("false")),
                ("self", &text("the same as another one here"))
            ]
        );
        let array = read(b"O:11:\"ArrayObject\":4:{i:0;i:0;i:1;a:1:{i:0;i:1;}i:2;a:0:{}i:3;N;}", true);
        assert!(!array.node.table().unwrap().list, "its class says more than its numbers");
        assert_eq!(read(b"C:3:\"Old\":5:{a|b|c}", true).node, text("a|b|c"));
        let floats = read(b"a:5:{i:0;d:INF;i:1;d:NAN;i:2;d:0.1;i:3;d:1.0E+100;i:4;d:-0;}", true);
        assert_eq!(rows(&floats.node)[3], ("3", &text("1.0E+100")));
    }

    /// Laravel's cache of a text, and a session, which is PHP's format in a text in PHP's format.
    #[test]
    fn a_text_in_phps_format_is_opened() {
        let page = read(b"s:12:\"<h1>Hi</h1>\n\";", true);
        assert_eq!(page, Readable { node: text("<h1>Hi</h1>\n"), format: Format::PhpText });
        assert_eq!(read(b"s:11:\"<h1>Hi</h1>\n\";", true).format, Format::Text, "12 bytes, not 11");
        let session = read(b"s:28:\"a:1:{s:4:\"name\";s:4:\"Budi\";}\";", true);
        assert_eq!((session.format, rows(&session.node)), (Format::Php, vec![("name", &text("Budi"))]));
        let session = read(b"s:15:\"{\"name\":\"Budi\"}\";", true);
        assert_eq!(rows(&session.node), [("name", &text("Budi"))], "sessions can be JSON too");
        assert_eq!(read(b"s:3:\"\xff\x00\x01\";", true).node, Node::Odd(3));
    }

    #[test]
    fn json_keeps_the_order_of_its_fields() {
        let r =
            read(br#"{"base":"USD","rates":{"IDR":16250,"SGD":1.29},"big":9007199254740993,"no":null,"l":[]}"#, true);
        assert_eq!(r.format, Format::Json);
        let found = rows(&r.node);
        assert_eq!(found.iter().map(|(k, _)| *k).collect::<Vec<_>>(), ["base", "rates", "big", "no", "l"]);
        assert_eq!(rows(found[1].1), [("IDR", &text("16250")), ("SGD", &text("1.29"))]);
        assert_eq!((found[2].1, found[3].1), (&text("9007199254740993"), &Node::Null), "no digit is lost");
        assert_eq!(read(b"[1, 2", true).format, Format::Text, "not JSON");
        let long = read(format!("[{}1]", "1,".repeat(5000)).as_bytes(), true);
        let t = long.node.table().unwrap();
        assert_eq!((t.total, t.rows.len(), t.list), (5001, MAX_ROWS, true));
    }

    #[test]
    fn what_is_neither_is_a_number_a_text_or_odd() {
        for number in ["17", "-4.5", "1798704000"] {
            assert_eq!(read(number.as_bytes(), true), Readable { node: text(number), format: Format::Number });
        }
        for plain in ["", "604 118", "+62", "-", "NaN", "inf", "N", "a:", "s:9", "i:5", "O:1", "Rp 5 \u{1f600}\n\tok"] {
            assert_eq!(read(plain.as_bytes(), true), Readable { node: text(plain), format: Format::Text }, "{plain:?}");
        }
        for odd in [&b"%PDF-1.7\n\xe2\xe3"[..], b"\x1f\x8b\x08", b"a\0b"] {
            assert_eq!(read(odd, true), Readable { node: Node::Odd(odd.len()), format: Format::Odd });
        }
        assert_eq!(name(b"photo:\xff\x00\n:caf\xc3\xa9"), "photo:\\xff\\x00\\n:caf\u{e9}");
    }

    /// The first bytes of a value that is too long for the page.
    #[test]
    fn the_beginning_of_a_value_is_read_as_far_as_it_goes() {
        let whole = "a:3:{i:0;s:3:\"one\";i:1;a:2:{s:1:\"k\";i:5;s:1:\"m\";s:6:\"caf\u{e9}s\";}i:2;s:5:\"three\";}";
        assert_eq!(read(whole.as_bytes(), true).format, Format::Php);
        for end in 1..whole.len() {
            let r = read(&whole.as_bytes()[..end], false);
            if end > 6 {
                assert_eq!(r.format, Format::Php, "{}", &whole[..end.min(40)]);
                let t = r.node.table().unwrap();
                assert_eq!(t.total, 3, "how many there are is known");
                assert!(t.list, "{t:?}");
            }
        }
        let r = read(&whole.as_bytes()[..45], false);
        assert_eq!(rows(rows(&r.node)[1].1), [("k", &text("5"))]);
        assert_eq!(read("caf\u{e9}".as_bytes().split_last().unwrap().1, false).node, text("caf"), "a cut letter");
        assert_eq!(read(b"s:500:\"<p>long", false), Readable { node: text("<p>long"), format: Format::PhpText });
        assert_eq!(read(b"{\"a\":1,\"b", false).format, Format::Text, "JSON has no end to go by");
    }

    /// Whatever an app writes there, reading it ends, with little on the stack.
    #[test]
    fn hostile_values_are_no_table() {
        let deep = "a:1:{i:0;".repeat(200_000);
        assert_eq!(read(deep.as_bytes(), true).format, Format::Text);
        assert_eq!(read(deep.as_bytes(), false).format, Format::Text);
        assert_eq!(read("[".repeat(200_000).as_bytes(), true).format, Format::Text);
        for bad in
            ["a:99999999999:{}", "a:-1:{}", "s:99999999999999999999:\"x\";", "a:1:{N;N;}", "a:1:{i:0;i:1;", "i:1;i:2;"]
        {
            assert_eq!(read(bad.as_bytes(), true).format, Format::Text, "{bad}");
        }
        let r = read(b"a:99999999999:{i:0;i:1;", false);
        assert_eq!((r.node.table().unwrap().total, r.node.table().unwrap().rows.len()), (99_999_999_999, 1));
    }
}
