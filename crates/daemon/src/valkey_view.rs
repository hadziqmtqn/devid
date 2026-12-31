//! What is in Valkey, for the app's viewer (D-073, C4): the names, what each holds, and deleting one. It
//! asks in small steps, so the sites do not wait for it, and it changes nothing but what a person deletes.
//! Values go to the page that asked and nowhere else.

use crate::{
    readable::{self, Format, Node},
    valkey::{Client, Reply},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    io,
    time::{Duration, Instant},
};

/// About how many names one step of the list has.
const PAGE: usize = 200;

/// How long one step looks for names. The page then says how far it came, and the person may go on.
const PATIENCE: Duration = Duration::from_millis(500);

/// How much of a text is read, and at how many bytes of rows Devid stops reading more of them.
const MAX_TEXT: i64 = 64 * 1024;
const MAX_ROWS: i64 = readable::MAX_ROWS as i64;

/// The names Laravel keeps beside a queue's own: one entry for each waiting job, the jobs for later, and
/// those a worker has taken.
const NOTIFY: &[u8] = b":notify";
const DELAYED: &[u8] = b":delayed";
const RESERVED: &[u8] = b":reserved";

fn err(msg: impl Into<String>) -> io::Error {
    io::Error::other(msg.into())
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Queue,
    Cache,
    Session,
    Other,
}

impl Kind {
    pub fn parse(name: &str) -> Option<Kind> {
        [Kind::Queue, Kind::Cache, Kind::Session, Kind::Other].into_iter().find(|k| k.name() == name)
    }

    fn name(self) -> &'static str {
        match self {
            Kind::Queue => "queue",
            Kind::Cache => "cache",
            Kind::Session => "session",
            Kind::Other => "other",
        }
    }
}

/// What a name says (C1): its kind, and its site if it starts as Devid's `.env` lines make it start
/// (`REDIS_PREFIX=blog:`). Nothing is guessed: the rest is `Other`, of no site.
#[derive(Debug, PartialEq)]
struct Named<'a> {
    kind: Kind,
    site: Option<&'a str>,
    /// The name in Valkey; of a queue's up to four names the first.
    name: &'a [u8],
    /// The part that tells it from the others of its kind and site.
    short: &'a [u8],
    /// The name that was asked about, which for a queue may be another of its four.
    whole: &'a [u8],
    /// Laravel's rate limits, tags and locks, whose names are codes, and Horizon's own data: the page keeps
    /// them folded.
    helper: bool,
}

fn named<'a>(db: u32, whole: &'a [u8], sites: &BTreeSet<String>) -> Named<'a> {
    let name = whole;
    let site = name.iter().position(|b| *b == b':').and_then(|at| {
        let site = std::str::from_utf8(&name[..at]).ok()?;
        sites.contains(site).then_some((site, &name[at + 1..]))
    });
    // Without a prefix of its own, a Laravel app has the one from its name: `laravel-database-`.
    let rest = site.map_or_else(|| after_word(name, b"database").unwrap_or(name), |(_, rest)| rest);
    let site = site.map(|(site, _)| site);
    if let Some(queue) = rest.strip_prefix(b"queues:") {
        let short = [NOTIFY, DELAYED, RESERVED].iter().find_map(|end| queue.strip_suffix(*end)).unwrap_or(queue);
        let name = &name[..name.len() - (queue.len() - short.len())];
        return Named { kind: Kind::Queue, site, name, short, whole, helper: false };
    }
    if let Some(short) = after_word(rest, b"cache") {
        let short = short.strip_prefix(b":").unwrap_or(short);
        let session = db == 0 && short.len() == 40 && short.iter().all(u8::is_ascii_alphanumeric);
        let kind = if session { Kind::Session } else { Kind::Cache };
        return Named { kind, site, name, short, whole, helper: !session && is_code(short) };
    }
    let horizon = rest.starts_with(b"horizon:") || after_word(name, b"horizon").is_some();
    let short = if site.is_some() { rest } else { name };
    Named { kind: Kind::Other, site, name, short, whole, helper: horizon }
}

/// What follows `<app>-cache-`, for the word `cache`: Laravel makes `<app>` from the app's name, and older
/// versions write `_` for `-`. Horizon's own prefix ends in `:`.
fn after_word<'a>(name: &'a [u8], word: &[u8]) -> Option<&'a [u8]> {
    let end = if word == b"horizon" { &b":"[..] } else { b"-_" };
    for (at, b) in name.iter().enumerate() {
        let rest = &name[at + 1..];
        if matches!(b, b'-' | b'_')
            && let Some(rest) = rest.strip_prefix(word)
            && let Some((next, rest)) = rest.split_first()
            && end.contains(next)
        {
            return Some(rest);
        }
        if !matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_') {
            return None;
        }
    }
    None
}

/// Whether a cached name is one of Laravel's codes: `5c785c03…` (a rate limit) and its `:timer`,
/// `0a4d55a8…:Budi` (a value with a tag), `tag:people:entries`, `framework/schedule-5c785c03…` (a lock).
fn is_code(short: &[u8]) -> bool {
    let short = short.strip_prefix(b"framework/schedule-").unwrap_or(short);
    let code = short.iter().take_while(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')).count();
    let ends = short.get(code).is_none_or(|b| *b == b':');
    (matches!(code, 32 | 40) && ends) || (short.starts_with(b"tag:") && short.ends_with(b":entries"))
}

/// A name for the page and back: any bytes, as pairs of hexadecimal digits.
fn to_id(name: &[u8]) -> String {
    name.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn from_id(id: &str) -> Result<Vec<u8>, String> {
    let digit = |b: &u8| (*b as char).to_digit(16).map(|d| d as u8);
    let pairs = id.as_bytes().chunks(2).map(|p| match p {
        [a, b] => Some(digit(a)? << 4 | digit(b)?),
        _ => None,
    });
    pairs.collect::<Option<Vec<u8>>>().ok_or_else(|| format!("{id:?} is not a name's id"))
}

/// What the person looks for. Empty, it is everything.
#[derive(Debug, Default)]
pub struct Search {
    /// Part of a name, in any case.
    pub text: String,
    pub kind: Option<Kind>,
    /// A site; "" for what is of no site.
    pub site: Option<String>,
}

impl Search {
    fn is_empty(&self) -> bool {
        self.text.is_empty() && self.kind.is_none() && self.site.is_none()
    }

    fn finds(&self, n: &Named) -> bool {
        self.kind.is_none_or(|k| k == n.kind)
            && self.site.as_deref().is_none_or(|s| s == n.site.unwrap_or_default())
            && (self.text.is_empty() || self.is_in(n))
    }

    /// Whether the text is in what the page shows of the name. It may begin before that, for who pastes a name
    /// from their code.
    fn is_in(&self, n: &Named) -> bool {
        let find = self.text.as_bytes();
        let shown = &n.name[(n.name.len() - n.short.len()).saturating_sub(find.len() - 1)..];
        match self.text.is_ascii() {
            true => shown.windows(find.len()).any(|w| w.eq_ignore_ascii_case(find)),
            false => String::from_utf8_lossy(shown).to_lowercase().contains(&self.text.to_lowercase()),
        }
    }
}

/// Where a step of the list ended: a database, and Valkey's own mark in it.
#[derive(Debug, Clone, PartialEq)]
struct Mark {
    db: u32,
    cursor: String,
}

impl Mark {
    fn parse(text: &str) -> Result<Mark, String> {
        let mark = text.split_once(':').and_then(|(db, cursor)| {
            let digits = !cursor.is_empty() && cursor.bytes().all(|b| b.is_ascii_digit());
            digits.then_some(Mark { db: db.parse().ok()?, cursor: cursor.into() })
        });
        mark.ok_or_else(|| format!("{text:?} is not where a list ended"))
    }
}

/// One step of the list: about `PAGE` names that `search` finds, from where the last step ended.
pub fn browse(port: u16, sites: &BTreeSet<String>, search: &Search, from: Option<&str>) -> io::Result<Value> {
    browse_for(port, sites, search, from, PATIENCE)
}

fn browse_for(
    port: u16,
    sites: &BTreeSet<String>,
    search: &Search,
    from: Option<&str>,
    patience: Duration,
) -> io::Result<Value> {
    let start = Instant::now();
    let mut mark = from.map(Mark::parse).transpose().map_err(err)?;
    let mut client = quiet(port)?;
    let (mut items, mut looked, mut seen) = (Vec::new(), 0, BTreeSet::new());
    let dbs = client.databases()?;
    'dbs: for (i, db) in dbs.iter().enumerate() {
        let mut cursor = match &mark {
            Some(m) if m.db > *db => continue,
            Some(m) if m.db == *db => m.cursor.clone(),
            _ => "0".into(),
        };
        client.call(&["SELECT", &db.to_string()])?;
        // Small steps while they find much, larger ones once most names are not what is looked for.
        let mut step: usize = 100;
        loop {
            let (next, names) = client.scan(&[b"SCAN", cursor.as_bytes()], step)?;
            cursor = next;
            looked += names.len();
            let mut found = Vec::new();
            for name in &names {
                let n = named(*db, name, sites);
                // Valkey may name one twice, and a queue has up to four names.
                if search.finds(&n) && !seen.contains(&(*db, n.name.to_vec())) {
                    seen.insert((*db, n.name.to_vec()));
                    found.push(n);
                }
            }
            if !search.is_empty() && found.len() * 10 < names.len() {
                step = (step * 2).min(1000);
            }
            client.look(*db, &found, &mut items)?;
            let done = cursor == "0";
            if items.len() >= PAGE || start.elapsed() >= patience {
                mark = match (done, dbs.get(i + 1)) {
                    (false, _) => Some(Mark { db: *db, cursor }),
                    (true, Some(next)) => Some(Mark { db: *next, cursor: "0".into() }),
                    (true, None) => None,
                };
                break 'dbs;
            }
            if done {
                mark = None;
                break;
            }
        }
    }
    let next = mark.map(|m| format!("{}:{}", m.db, m.cursor));
    Ok(json!({"ok": true, "items": items, "next": next, "looked": looked}))
}

/// What one name holds.
pub fn read(port: u16, sites: &BTreeSet<String>, db: u32, name: &[u8]) -> io::Result<Value> {
    let mut client = quiet(port)?;
    client.call(&["SELECT", &db.to_string()])?;
    let n = named(db, name, sites);
    if n.kind == Kind::Queue
        && let Some(queue) = client.queue(n.name)?
    {
        return Ok(json!({"ok": true, "queue": queue}));
    }
    let Reply::Text(kind) = client.call(&[b"TYPE", name])? else { return Err(err("Valkey named no type")) };
    let kind = String::from_utf8_lossy(&kind).into_owned();
    let left = client.call(&[b"PTTL", name])?.number().unwrap_or(-2);
    if kind == "none" || left == -2 {
        return Ok(json!({"ok": true, "gone": true}));
    }
    let bytes = match kind.as_str() {
        "string" => client.call(&[b"STRLEN", name])?.number(),
        _ => client.call(&[&b"MEMORY"[..], b"USAGE", name])?.number(),
    }
    .unwrap_or(0);
    let mut reply = json!({"ok": true, "type": kind, "left": seconds(left), "bytes": bytes});
    let set = |reply: &mut Value, shown: &str, value: Value, format: &str, total: i64| {
        reply["as"] = shown.into();
        reply["value"] = value;
        reply["format"] = format.into();
        reply["total"] = total.into();
    };
    let read = match kind.as_str() {
        "string" => {
            let whole = bytes <= MAX_TEXT;
            let Reply::Text(text) = client.call(&[b"GETRANGE", name, b"0", (MAX_TEXT - 1).to_string().as_bytes()])?
            else {
                return Err(err("Valkey's value is no text"));
            };
            let r = readable::read(&text, whole);
            let shown = match &r.node {
                _ if r.format == Format::Odd => "odd",
                Node::Table(_) => "table",
                _ => "text",
            };
            set(&mut reply, shown, r.node.json(), r.format.name(), 0);
            reply["class"] = r.format.class().into();
            reply["cut"] = (!whole).then_some(text.len()).into();
            Ok(())
        }
        "list" => client.list(name, b"LLEN", b"LRANGE", &[]).map(|(total, rows)| {
            let rows: Vec<Value> = rows.iter().map(|r| Node::of(r).json()).collect();
            set(&mut reply, "list", json!(rows), "list", total);
        }),
        "zset" => client.list(name, b"ZCARD", b"ZRANGE", &[b"REV", b"WITHSCORES"]).map(|(total, rows)| {
            set(&mut reply, "scores", pairs(&rows), "scores", total);
        }),
        "set" => client.members(name, b"SCARD", b"SSCAN", 1).map(|(total, rows)| {
            let rows: Vec<Value> = rows.iter().map(|r| Node::of(r).json()).collect();
            set(&mut reply, "set", json!(rows), "set", total);
        }),
        "hash" => client.members(name, b"HLEN", b"HSCAN", 2).map(|(total, rows)| {
            set(&mut reply, "fields", pairs(&rows), "fields", total);
        }),
        _ => Err(err("a type without rows")),
    };
    if read.is_err() {
        // A type that is no rows, such as a stream, or one row that is too large to fetch.
        set(&mut reply, "odd", Value::Null, "odd", 0);
    }
    Ok(reply)
}

/// `[name, value]` for each two.
fn pairs(rows: &[Vec<u8>]) -> Value {
    rows.as_chunks::<2>().0.iter().map(|p| json!([readable::name(&p[0]), Node::of(&p[1]).json()])).collect()
}

/// Delete one name, or one `job` of a queue. False when it was gone already.
pub fn delete(port: u16, sites: &BTreeSet<String>, db: u32, name: &[u8], job: Option<&str>) -> io::Result<bool> {
    let mut client = quiet(port)?;
    client.call(&["SELECT", &db.to_string()])?;
    let n = named(db, name, sites);
    let queue = n.kind == Kind::Queue && client.queue(n.name)?.is_some();
    let gone = |reply: Reply| reply.number() != Some(1);
    let Some(job) = job else {
        return match queue {
            true => Err(err("Devid deletes a queue's jobs one at a time")),
            false => client.call(&[b"UNLINK", name]).map(|r| !gone(r)),
        };
    };
    if !queue {
        return Err(err("there is no such queue"));
    }
    // The page has the job's code only; a worker may have taken the job meanwhile.
    let (_, waiting) = client.list(n.name, b"LLEN", b"LRANGE", &[])?;
    if let Some(found) = waiting.iter().find(|j| job_id(j) == job) {
        if gone(client.call(&[b"LREM", n.name, b"1", found])?) {
            return Ok(false);
        }
        // Laravel's workers take one entry here with each job.
        client.call(&[b"LPOP", [n.name, NOTIFY].concat().as_slice()])?;
        return Ok(true);
    }
    let later = [n.name, DELAYED].concat();
    let (_, jobs) = client.list(&later, b"ZCARD", b"ZRANGE", &[b"WITHSCORES"])?;
    match jobs.as_chunks::<2>().0.iter().find(|j| job_id(&j[0]) == job) {
        Some(found) => client.call(&[b"ZREM", later.as_slice(), &found[0]]).map(|r| !gone(r)),
        None => Ok(false),
    }
}

/// A connection whose looks do not count as use: what was used least still goes first when the memory is full.
fn quiet(port: u16) -> io::Result<Client> {
    let mut client = Client::connect(port)?;
    match client.call(&["CLIENT", "NO-TOUCH", "ON"]) {
        Ok(_) => Ok(client),
        Err(e) if e.to_string().starts_with("LOADING") => {
            Err(err("Valkey is still reading its saved data; try again in a moment"))
        }
        Err(e) => Err(e),
    }
}

/// `PTTL`'s answer in seconds, rounded up; None for what stays.
fn seconds(left: i64) -> Option<i64> {
    (left >= 0).then_some((left + 999) / 1000)
}

fn job_id(job: &[u8]) -> String {
    to_id(ring::digest::digest(&ring::digest::SHA256, job).as_ref())
}

/// What a job says of itself. Laravel writes it as JSON, with the job's own object in PHP's format in it.
fn job(bytes: &[u8]) -> Value {
    let told: Value = serde_json::from_slice(bytes).unwrap_or_default();
    let name = told["displayName"].as_str().or(told["job"].as_str());
    let object = told["data"]["command"].as_str().and_then(|c| readable::php(c.as_bytes(), true));
    let data = match object {
        Some(Node::Table(mut object)) => {
            let all = object.rows.len();
            object.rows.retain(|(field, value)| !is_laravels(field, value));
            object.total -= all - object.rows.len();
            Node::Table(object)
        }
        _ => match readable::read(bytes, true).node {
            Node::Table(t) => t.get("data").cloned().unwrap_or(Node::Table(t)),
            node => node,
        },
    };
    json!({
        "id": job_id(bytes),
        "name": name.map(|n| n.rsplit('\\').next().unwrap_or(n)),
        "tries": told["attempts"].as_i64(),
        // Laravel 12 and later say when it was added; Horizon always does, as a text.
        "added": seconds_since_1970(&told["createdAt"]).or_else(|| seconds_since_1970(&told["pushedAt"])),
        "data": data.json(),
    })
}

fn seconds_since_1970(time: &Value) -> Option<i64> {
    time.as_f64().or_else(|| time.as_str()?.parse().ok()).map(|t| t as i64)
}

/// A field that Laravel gives every job, not one of the app's own: a delay, which the page tells anyway, and
/// the others while they are empty.
fn is_laravels(field: &str, value: &Node) -> bool {
    let empty = *value == Node::Null || value.table().is_some_and(|t| t.total == 0);
    match field {
        "job" | "delay" => true,
        "connection"
        | "queue"
        | "afterCommit"
        | "middleware"
        | "chained"
        | "chainConnection"
        | "chainQueue"
        | "chainCatchCallbacks"
        | "messageGroup"
        | "deduplicator"
        | "batchId"
        | "fakeBatch" => empty,
        _ => false,
    }
}

impl Client {
    /// The databases that hold something, in order.
    fn databases(&mut self) -> io::Result<Vec<u32>> {
        let Reply::Text(info) = self.call(&["INFO", "keyspace"])? else { return Err(err("Valkey's INFO has no text")) };
        let info = String::from_utf8_lossy(&info).into_owned();
        let mut dbs: Vec<u32> =
            info.lines().filter_map(|l| l.split_once(':')?.0.strip_prefix("db")?.parse().ok()).collect();
        dbs.sort_unstable();
        Ok(dbs)
    }

    /// One step of `SCAN` and the like: where the next one begins, "0" after the last, and what it found.
    fn scan(&mut self, command: &[&[u8]], count: usize) -> io::Result<(String, Vec<Vec<u8>>)> {
        let count = count.to_string();
        let Reply::List(parts) = self.call(&[command, &[b"COUNT", count.as_bytes()]].concat())? else {
            return Err(err("Valkey's SCAN has no list"));
        };
        match <[Reply; 2]>::try_from(parts) {
            Ok([Reply::Text(next), Reply::List(found)]) => {
                let texts = found.into_iter().filter_map(|r| if let Reply::Text(t) = r { Some(t) } else { None });
                Ok((String::from_utf8_lossy(&next).into_owned(), texts.collect()))
            }
            _ => Err(err("Valkey's SCAN has no names")),
        }
    }

    /// The rows of the list for `found`, with one question for each and one wait for all. What has gone
    /// meanwhile is left out.
    fn look(&mut self, db: u32, found: &[Named], items: &mut Vec<Value>) -> io::Result<()> {
        let mut ask: Vec<Vec<Vec<u8>>> = Vec::new();
        for n in found {
            let name = n.name.to_vec();
            match n.kind {
                Kind::Queue => ask.extend(sizes(n.name)),
                _ => ask.push(vec![b"PTTL".into(), name]),
            }
        }
        let mut answers = self.call_all(&ask)?.into_iter();
        for n in found {
            let mut item = json!({
                "id": to_id(n.name), "db": db, "kind": n.kind.name(), "site": n.site, "name": readable::name(n.short),
                "full": readable::name(n.name), "helper": n.helper,
            });
            if n.kind == Kind::Queue {
                let sizes: Vec<Reply> = answers.by_ref().take(4).collect();
                match sizes[..].iter().map(Reply::number).collect::<Option<Vec<i64>>>() {
                    Some(s) if s.iter().all(|n| *n == 0) => continue,
                    Some(s) => item["jobs"] = json!({"waiting": s[0], "later": s[2], "running": s[3]}),
                    // Not a queue of Laravel's after all.
                    None => {
                        let left = self.call(&[b"PTTL", n.whole])?.number().unwrap_or(-2);
                        if left == -2 {
                            continue;
                        }
                        let short = &n.whole[n.site.map_or(0, |s| s.len() + 1)..];
                        item["id"] = to_id(n.whole).into();
                        item["kind"] = Kind::Other.name().into();
                        item["name"] = readable::name(short).into();
                        item["full"] = readable::name(n.whole).into();
                        item["left"] = seconds(left).into();
                    }
                }
            } else {
                match answers.next().as_ref().and_then(Reply::number) {
                    None | Some(-2) => continue,
                    Some(left) => item["left"] = seconds(left).into(),
                }
            }
            items.push(item);
        }
        Ok(())
    }

    /// A queue's jobs, from its up to four names; None if the names hold something else.
    fn queue(&mut self, name: &[u8]) -> io::Result<Option<Value>> {
        let sizes: Vec<Option<i64>> = self.call_all(&sizes(name))?.iter().map(Reply::number).collect();
        let [Some(waiting), Some(notify), Some(later), Some(running)] = sizes[..] else { return Ok(None) };
        let all = [(waiting, &b""[..]), (notify, NOTIFY), (later, DELAYED), (running, RESERVED)];
        let names: Vec<String> =
            all.iter().filter(|(n, _)| *n > 0).map(|(_, end)| readable::name(&[name, end].concat())).collect();
        let (_, jobs) = self.list(name, b"LLEN", b"LRANGE", &[])?;
        let mut timed = |end: &[u8]| -> io::Result<Vec<Value>> {
            let (_, jobs) = self.list(&[name, end].concat(), b"ZCARD", b"ZRANGE", &[b"WITHSCORES"])?;
            Ok(jobs
                .as_chunks::<2>()
                .0
                .iter()
                .map(|j| {
                    let mut told = job(&j[0]);
                    told["due"] = String::from_utf8_lossy(&j[1]).parse::<f64>().ok().map(|t| t as i64).into();
                    told
                })
                .collect())
        };
        Ok(Some(json!({
            "names": names,
            "running": {"total": running, "jobs": timed(RESERVED)?},
            "later": {"total": later, "jobs": timed(DELAYED)?},
            "waiting": {"total": waiting, "jobs": jobs.iter().map(|j| job(j)).collect::<Vec<_>>()},
        })))
    }

    /// How many rows a list or a set with scores has, and the first ones: up to 100, and fewer when they are
    /// large, so it asks for one row first and then for more at a time. With scores, each row is two texts.
    fn list(&mut self, name: &[u8], size: &[u8], range: &[u8], how: &[&[u8]]) -> io::Result<(i64, Vec<Vec<u8>>)> {
        let total = self.call(&[size, name])?.number().ok_or_else(|| err("Valkey gave no size"))?;
        let (mut rows, mut from, mut step, mut bytes) = (Vec::new(), 0, 1, 0);
        while from < total.min(MAX_ROWS) && bytes < MAX_TEXT as usize {
            let to = (from + step).min(MAX_ROWS) - 1;
            let (first, last) = (from.to_string(), to.to_string());
            let Reply::List(more) = self.call(&[&[range, name, first.as_bytes(), last.as_bytes()], how].concat())?
            else {
                return Err(err("Valkey gave no rows"));
            };
            if more.is_empty() {
                break;
            }
            for text in more {
                if let Reply::Text(text) = text {
                    bytes += text.len();
                    rows.push(text);
                }
            }
            (from, step) = (to + 1, step * 4);
        }
        Ok((total, rows))
    }

    /// The same for a set or for fields, which have no order; `each` is how many texts make a row.
    fn members(&mut self, name: &[u8], size: &[u8], scan: &[u8], each: usize) -> io::Result<(i64, Vec<Vec<u8>>)> {
        let total = self.call(&[size, name])?.number().ok_or_else(|| err("Valkey gave no size"))?;
        let (mut rows, mut seen) = (Vec::new(), BTreeSet::new());
        let (mut cursor, mut step, mut bytes) = ("0".to_string(), 1, 0);
        loop {
            let (next, found) = self.scan(&[scan, name, cursor.as_bytes()], step)?;
            for row in found.chunks_exact(each) {
                if seen.len() < MAX_ROWS as usize && seen.insert(row[0].clone()) {
                    bytes += row.iter().map(Vec::len).sum::<usize>();
                    rows.extend_from_slice(row);
                }
            }
            if next == "0" || seen.len() >= MAX_ROWS as usize || bytes >= MAX_TEXT as usize {
                return Ok((total, rows));
            }
            (cursor, step) = (next, (step * 4).min(MAX_ROWS as usize));
        }
    }
}

/// The questions for the size of a queue's four names.
fn sizes(queue: &[u8]) -> [Vec<Vec<u8>>; 4] {
    [(&b"LLEN"[..], &b""[..]), (b"LLEN", NOTIFY), (b"ZCARD", DELAYED), (b"ZCARD", RESERVED)]
        .map(|(ask, end)| vec![ask.to_vec(), [queue, end].concat()])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::BTreeMap,
        io::{BufReader, Write},
        net::{TcpListener, TcpStream},
        sync::{Arc, Mutex},
        thread,
    };

    /// What a stand-in for Valkey holds under one name.
    #[derive(Clone, Debug, PartialEq)]
    enum Held {
        Text(Vec<u8>),
        List(Vec<Vec<u8>>),
        Scores(Vec<(Vec<u8>, i64)>),
        Set(Vec<Vec<u8>>),
        Fields(Vec<(Vec<u8>, Vec<u8>)>),
        Stream,
    }

    type Data = Arc<Mutex<BTreeMap<(u32, Vec<u8>), (Held, i64)>>>;

    /// The few commands the viewer sends, answered as Valkey 9.1 does; scripts/db-e2e.sh asks the real one.
    fn answer(data: &Data, db: &mut u32, command: &[Vec<u8>]) -> Vec<u8> {
        let mut data = data.lock().unwrap();
        let word = |i: usize| String::from_utf8_lossy(command.get(i).map_or(&[][..], |w| w)).into_owned();
        let bulk = |t: &[u8]| [format!("${}\r\n", t.len()).as_bytes(), t, b"\r\n"].concat();
        let list = |texts: &[Vec<u8>]| {
            [format!("*{}\r\n", texts.len()).into_bytes(), texts.iter().flat_map(|t| bulk(t)).collect()].concat()
        };
        let int = |n: i64| format!(":{n}\r\n").into_bytes();
        let wrong = b"-WRONGTYPE Operation against a key holding the wrong kind of value\r\n".to_vec();
        // One step of SCAN, SSCAN or HSCAN: the cursor is where the next one begins.
        let step = |all: Vec<Vec<Vec<u8>>>, at: usize, count: usize| {
            let end = (at + count).min(all.len());
            let next = if end == all.len() { 0 } else { end };
            [b"*2\r\n".to_vec(), bulk(next.to_string().as_bytes()), list(&all[at.min(end)..end].concat())].concat()
        };
        let slice = |n: usize| {
            let (from, to) = (word(2).parse::<usize>().unwrap(), word(3).parse::<usize>().unwrap() + 1);
            from.min(n)..to.min(n)
        };
        let key = (*db, command.get(1).cloned().unwrap_or_default());
        let held = data.get(&key).cloned();
        let size = |held: &Option<(Held, i64)>| match held {
            Some((Held::List(l) | Held::Set(l), _)) => l.len(),
            Some((Held::Scores(l), _)) => l.len(),
            Some((Held::Fields(l), _)) => l.len(),
            _ => 0,
        } as i64;
        match (word(0).as_str(), &held) {
            ("CLIENT", _) => b"+OK\r\n".to_vec(),
            ("SELECT", _) => {
                *db = word(1).parse().unwrap();
                b"+OK\r\n".to_vec()
            }
            ("INFO", _) => {
                let mut dbs = BTreeMap::new();
                data.keys().for_each(|(db, _)| *dbs.entry(db).or_insert(0) += 1);
                let lines = dbs.iter().map(|(db, n)| format!("db{db}:keys={n},expires=0,avg_ttl=0\r\n"));
                bulk(format!("# Keyspace\r\n{}", lines.collect::<String>()).as_bytes())
            }
            ("SCAN", _) => {
                let names = data.keys().filter(|(d, _)| d == db).map(|(_, n)| vec![n.clone()]).collect();
                step(names, word(1).parse().unwrap(), word(3).parse().unwrap())
            }
            ("PTTL", held) => int(held.as_ref().map_or(-2, |h| h.1)),
            ("TYPE", held) => match held.as_ref().map(|h| &h.0) {
                None => b"+none\r\n".to_vec(),
                Some(Held::Text(_)) => b"+string\r\n".to_vec(),
                Some(Held::List(_)) => b"+list\r\n".to_vec(),
                Some(Held::Scores(_)) => b"+zset\r\n".to_vec(),
                Some(Held::Set(_)) => b"+set\r\n".to_vec(),
                Some(Held::Fields(_)) => b"+hash\r\n".to_vec(),
                Some(Held::Stream) => b"+stream\r\n".to_vec(),
            },
            ("MEMORY", _) => int(99),
            ("STRLEN", Some((Held::Text(t), _))) => int(t.len() as i64),
            ("GETRANGE", Some((Held::Text(t), _))) => bulk(&t[slice(t.len())]),
            ("LLEN", None | Some((Held::List(_), _)))
            | ("ZCARD", None | Some((Held::Scores(_), _)))
            | ("SCARD", Some((Held::Set(_), _)))
            | ("HLEN", Some((Held::Fields(_), _))) => int(size(&held)),
            ("LRANGE" | "ZRANGE", None) => list(&[]),
            ("LRANGE", Some((Held::List(l), _))) => list(&l[slice(l.len())]),
            ("ZRANGE", Some((Held::Scores(l), _))) => {
                let mut l = l.clone();
                l.sort_by_key(|(_, score)| *score);
                if word(4) == "REV" {
                    l.reverse();
                }
                list(&l[slice(l.len())].iter().flat_map(|(t, s)| [t.clone(), s.to_string().into()]).collect::<Vec<_>>())
            }
            ("SSCAN", Some((Held::Set(l), _))) => {
                step(l.iter().map(|m| vec![m.clone()]).collect(), word(2).parse().unwrap(), word(4).parse().unwrap())
            }
            ("HSCAN", Some((Held::Fields(l), _))) => {
                let rows = l.iter().map(|(k, v)| vec![k.clone(), v.clone()]).collect();
                step(rows, word(2).parse().unwrap(), word(4).parse().unwrap())
            }
            ("UNLINK", held) => {
                data.remove(&key);
                int(held.is_some() as i64)
            }
            ("LPOP", None) => b"$-1\r\n".to_vec(),
            ("LPOP" | "LREM" | "ZREM", held) => {
                let gone = match data.get_mut(&key).map(|h| &mut h.0) {
                    Some(Held::List(l)) if word(0) == "LPOP" => Some(l.remove(0)),
                    Some(Held::List(l)) => l.iter().position(|j| *j == command[3]).map(|at| l.remove(at)),
                    Some(Held::Scores(l)) => l.iter().position(|j| j.0 == command[2]).map(|at| l.remove(at).0),
                    _ => return wrong,
                };
                if size(held) == 1 && gone.is_some() {
                    data.remove(&key);
                }
                if word(0) == "LPOP" { bulk(&gone.unwrap()) } else { int(gone.is_some() as i64) }
            }
            _ => wrong,
        }
    }

    /// A stand-in for Valkey with `held` in it: its port, and what it holds.
    fn valkey<const N: usize>(held: [(u32, &[u8], Held, i64); N]) -> (u16, Data) {
        let data: Data =
            Arc::new(Mutex::new(held.map(|(db, name, held, left)| ((db, name.to_vec()), (held, left))).into()));
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let (port, held) = (server.local_addr().unwrap().port(), data.clone());
        thread::spawn(move || {
            for conn in server.incoming() {
                let conn: TcpStream = conn.unwrap();
                let (mut out, mut from, mut db) = (conn.try_clone().unwrap(), BufReader::new(conn), 0);
                while let Ok(Reply::List(words)) = crate::valkey::read_reply(&mut from, 0) {
                    let words = words.into_iter().map(|w| if let Reply::Text(t) = w { t } else { panic!("{w:?}") });
                    out.write_all(&answer(&held, &mut db, &words.collect::<Vec<_>>())).unwrap();
                }
            }
        });
        (port, data)
    }

    fn sites() -> BTreeSet<String> {
        ["blog", "shop", "my-shop"].map(String::from).into()
    }

    fn text(t: &[u8]) -> Held {
        Held::Text(t.to_vec())
    }

    fn all(port: u16, search: &Search) -> Vec<Value> {
        let reply = browse(port, &sites(), search, None).unwrap();
        assert_eq!(reply["next"], Value::Null);
        reply["items"].as_array().unwrap().clone()
    }

    fn names(items: &[Value]) -> Vec<&str> {
        items.iter().map(|i| i["name"].as_str().unwrap()).collect()
    }

    /// The names Laravel 13 wrote in C1, with Devid's `.env` lines and without a prefix.
    #[test]
    fn a_name_says_its_kind_and_its_site() {
        let session = "8fK2mVxT3nRbQ7wLzYpD5sHcJ9gAeUk4iNoXq9Zt";
        let code = "5c785c036466adea360111aa28563bfd556b5fba";
        let sites = sites();
        for (db, name, kind, site, short, helper) in [
            (1, "shop:laravel-cache-products.featured", Kind::Cache, Some("shop"), "products.featured", false),
            (1, "my-shop:my_shop_cache_a:b", Kind::Cache, Some("my-shop"), "a:b", false),
            (1, "blog:laravel_cache_:old", Kind::Cache, Some("blog"), "old", false),
            (1, &format!("shop:laravel-cache-{code}"), Kind::Cache, Some("shop"), code, true),
            (1, &format!("shop:laravel-cache-{code}:timer"), Kind::Cache, Some("shop"), &format!("{code}:timer"), true),
            (1, "shop:laravel-cache-tag:people:entries", Kind::Cache, Some("shop"), "tag:people:entries", true),
            (1, "shop:laravel-cache-facade", Kind::Cache, Some("shop"), "facade", false),
            (0, &format!("blog:laravel-cache-{session}"), Kind::Session, Some("blog"), session, false),
            (1, &format!("blog:laravel-cache-{session}"), Kind::Cache, Some("blog"), session, false),
            (0, &format!("blog:laravel-cache-{session}x"), Kind::Cache, Some("blog"), &format!("{session}x"), false),
            (0, "shop:queues:default", Kind::Queue, Some("shop"), "default", false),
            (0, "shop:queues:default:notify", Kind::Queue, Some("shop"), "default", false),
            (0, "shop:queues:high:reserved", Kind::Queue, Some("shop"), "high", false),
            (0, "blog:horizon:masters", Kind::Other, Some("blog"), "horizon:masters", true),
            (0, "blog:leaderboard", Kind::Other, Some("blog"), "leaderboard", false),
            (0, "laravel_horizon:recent_jobs", Kind::Other, None, "laravel_horizon:recent_jobs", true),
            (0, "laravel-database-queues:default:delayed", Kind::Queue, None, "default", false),
            (1, "laravel-database-laravel-cache-a", Kind::Cache, None, "a", false),
            (0, "laravel-database-counter", Kind::Other, None, "laravel-database-counter", false),
            // A site that Devid does not serve, and words that only look like Laravel's.
            (0, "gone:leaderboard", Kind::Other, None, "gone:leaderboard", false),
            (0, "wp_posts:cache-1", Kind::Other, None, "wp_posts:cache-1", false),
            (0, "cache-1", Kind::Other, None, "cache-1", false),
            (0, "", Kind::Other, None, "", false),
        ] {
            let n = named(db, name.as_bytes(), &sites);
            assert_eq!((n.kind, n.site, n.short, n.helper), (kind, site, short.as_bytes(), helper), "{db} {name}");
            assert!(n.name.ends_with(short.as_bytes()) && n.whole == name.as_bytes());
        }
    }

    #[test]
    fn any_bytes_survive_the_way_to_the_page_and_back() {
        let every: Vec<u8> = (0..=255).collect();
        assert_eq!(from_id(&to_id(&every)).unwrap(), every);
        assert_eq!(from_id("").unwrap(), b"");
        for bad in ["a", "zz", "0\u{e9}", "+1"] {
            assert!(from_id(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_list_has_names_with_their_time_left_and_queues_as_one() {
        let binary = b"blog:\xff\x00\r\n*1\r\n";
        let (port, data) = valkey([
            (0, b"shop:queues:default", Held::List(vec![b"{}".into(); 3]), -1),
            (0, b"shop:queues:default:notify", Held::List(vec![b"1".into(); 3]), -1),
            (0, b"shop:queues:default:delayed", Held::Scores(vec![(b"{}".into(), 9)]), -1),
            (0, b"shop:queues:mine", text(b"not Laravel's"), 5000),
            (0, binary, text(b"x"), -1),
            (1, b"shop:laravel-cache-Caf\xc3\xa9", text(b"x"), 61_001),
            (7, b"blog:later", text(b"x"), 0),
        ]);
        let items = all(port, &Search::default());
        assert_eq!(names(&items), ["\\xff\\x00\\r\\n*1\\r\\n", "default", "queues:mine", "Caf\u{e9}", "later"]);
        assert_eq!(items[0]["id"], to_id(binary));
        assert_eq!(items[1]["jobs"], json!({"waiting": 3, "later": 1, "running": 0}));
        assert_eq!((&items[2]["kind"], &items[2]["left"]), (&json!("other"), &json!(5)), "a text is no queue");
        assert_eq!((&items[3]["left"], &items[3]["db"]), (&json!(62), &json!(1)));
        assert_eq!((&items[0]["left"], &items[4]["left"]), (&Value::Null, &json!(0)));

        let find = |text: &str| Search { text: text.into(), ..Search::default() };
        assert_eq!(names(&all(port, &find("CAF"))), ["Caf\u{e9}"], "in any case");
        assert_eq!(names(&all(port, &find("\u{c9}"))), ["Caf\u{e9}"]);
        assert_eq!(names(&all(port, &find("shop:laravel-cache-caf"))), ["Caf\u{e9}"], "a whole name");
        assert_eq!(names(&all(port, &find("laravel"))), [""; 0], "what the page does not show");
        let of = |kind, site: Option<&str>| Search { kind, site: site.map(Into::into), ..Search::default() };
        assert_eq!(names(&all(port, &of(None, Some("blog")))), ["\\xff\\x00\\r\\n*1\\r\\n", "later"]);
        assert_eq!(names(&all(port, &of(Some(Kind::Cache), None))), ["Caf\u{e9}"]);
        assert!(all(port, &of(None, Some(""))).is_empty(), "every name has a site");

        data.lock().unwrap().clear();
        assert!(all(port, &Search::default()).is_empty());
    }

    /// A step ends after about 200 names or half a second, and the next goes on where it ended.
    #[test]
    fn a_long_list_comes_in_steps() {
        let (port, data) = valkey([]);
        for i in 0..450 {
            data.lock().unwrap().insert((0, format!("blog:{i:03}").into()), (text(b"x"), -1));
            data.lock().unwrap().insert((3, format!("shop:{i:03}").into()), (text(b"x"), -1));
        }
        for (patience, steps) in [(PATIENCE, 5), (Duration::ZERO, 10)] {
            let (mut from, mut found, mut looked, mut n) = (None::<String>, BTreeSet::new(), 0, 0);
            loop {
                let reply = browse_for(port, &sites(), &Search::default(), from.as_deref(), patience).unwrap();
                found.extend(names(reply["items"].as_array().unwrap()).iter().map(|n| n.to_string()));
                (looked, n) = (looked + reply["looked"].as_u64().unwrap(), n + 1);
                match reply["next"].as_str() {
                    Some(next) => from = Some(next.into()),
                    None => break,
                }
            }
            assert_eq!((looked, found.len(), n), (900, 450, steps));
        }
        for bad in ["", "0", "x:1", "0:", "0:1 MATCH"] {
            assert!(browse(port, &sites(), &Search::default(), Some(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn each_kind_of_value_is_read() {
        let long = "x".repeat(70_000).into_bytes();
        let (port, _) = valkey([
            (1, b"blog:laravel-cache-user", text(b"O:4:\"User\":1:{s:4:\"name\";s:3:\"Ani\";}"), 1500),
            (0, b"json", text(b"{\"b\":1,\"a\":[true]}"), -1),
            (0, b"long", text(&long), -1),
            (0, b"photo", text(b"\xff\xd8\xff\xe0"), -1),
            (0, b"list", Held::List((0..250).map(|i| format!("row {i}").into()).collect()), -1),
            (0, b"large", Held::List(vec![vec![b'y'; 40_000]; 50]), -1),
            (0, b"scores", Held::Scores(vec![(b"budi".into(), 7), (b"ani".into(), 120)]), -1),
            (0, b"set", Held::Set((0..150).map(|i| format!("{i}").into()).collect()), -1),
            (0, b"hash", Held::Fields(vec![(b"n\xff".into(), b"v".into()), (b"p".into(), b"\0".into())]), -1),
            (0, b"stream", Held::Stream, -1),
        ]);
        let get = |db, name: &str| read(port, &sites(), db, name.as_bytes()).unwrap();
        let user = get(1, "blog:laravel-cache-user");
        assert_eq!((&user["class"], &user["left"], &user["bytes"]), (&json!("User"), &json!(2), &json!(36)));
        assert_eq!(user["value"]["rows"], json!([["name", "Ani"]]));
        assert_eq!(get(0, "json")["value"]["rows"][0], json!(["b", "1"]), "in the order it is written");
        let r = get(0, "long");
        assert_eq!((&r["as"], &r["bytes"], &r["cut"]), (&json!("text"), &json!(70_000), &json!(65_536)));
        assert_eq!(r["value"].as_str().unwrap().len(), 65_536);
        assert_eq!(get(0, "photo")["as"], "odd");
        let r = get(0, "list");
        assert_eq!((&r["total"], r["value"].as_array().unwrap().len()), (&json!(250), 100));
        assert_eq!((&r["value"][99], &r["as"]), (&json!("row 99"), &json!("list")));
        assert!(get(0, "large")["value"].as_array().unwrap().len() <= 5, "it stops once it has much");
        assert_eq!(get(0, "scores")["value"], json!([["ani", "120"], ["budi", "7"]]), "the highest first");
        let r = get(0, "set");
        assert_eq!((&r["total"], r["value"].as_array().unwrap().len()), (&json!(150), 100));
        assert_eq!(get(0, "hash")["value"], json!([["n\\xff", "v"], ["p", {"odd": 1}]]));
        let r = get(0, "stream");
        assert_eq!((&r["as"], &r["type"], &r["value"]), (&json!("odd"), &json!("stream"), &Value::Null));
        assert_eq!(get(0, "nothing")["gone"], true);
    }

    /// A job as Laravel 13 writes it, with a field that is not public in its object.
    fn payload(order: u32, more: &str) -> Vec<u8> {
        let object = format!(
            "O:20:\\\"App\\\\Jobs\\\\SendReceipt\\\":5:{{s:5:\\\"order\\\";i:{order};\
             s:24:\\\"\\u0000App\\\\Jobs\\\\SendReceipt\\u0000to\\\";s:3:\\\"ani\\\";s:3:\\\"job\\\";N;\
             s:5:\\\"queue\\\";N;s:10:\\\"middleware\\\";a:0:{{}}}}"
        );
        let class = "App\\\\Jobs\\\\SendReceipt";
        format!(
            "{{\"displayName\":\"{class}\",\"job\":\"Illuminate\\\\Queue\\\\CallQueuedHandler@call\",\
             \"data\":{{\"commandName\":\"{class}\",\"command\":\"{object}\"}},\"attempts\":0{more}}}"
        )
        .into_bytes()
    }

    #[test]
    fn a_queue_is_read_as_its_jobs() {
        let mut one = payload(1, ",\"createdAt\":1798704000");
        let told = job(&one);
        assert_eq!(
            (&told["name"], &told["added"], &told["tries"]),
            (&json!("SendReceipt"), &json!(1798704000), &json!(0))
        );
        assert_eq!(told["data"]["rows"], json!([["order", "1"], ["to", "ani"]]), "without Laravel's own fields");
        assert_eq!((&told["data"]["total"], &told["data"]["class"]), (&json!(2), &json!("App\\Jobs\\SendReceipt")));
        assert_eq!(job(&payload(1, ",\"pushedAt\":\"1798704000.5123\""))["added"], 1798704000, "Horizon's");
        let plain = job(b"{\"job\":\"Report@run\",\"data\":{\"month\":\"12\"}}");
        assert_eq!((&plain["name"], &plain["data"]["rows"]), (&json!("Report@run"), &json!([["month", "12"]])));
        assert_eq!(job(b"\xff")["data"], json!({"odd": 1}));

        let (two, later) = (payload(2, ""), payload(3, ""));
        let (port, data) = valkey([
            (0, b"shop:queues:default", Held::List(vec![one.clone(), two.clone(), one.clone()]), -1),
            (0, b"shop:queues:default:notify", Held::List(vec![b"1".into(); 3]), -1),
            (0, b"shop:queues:default:delayed", Held::Scores(vec![(later.clone(), 1798705000)]), -1),
            (0, b"shop:queues:default:reserved", Held::Scores(vec![(payload(4, ""), 1798704090)]), -1),
        ]);
        let queue = |name: &[u8]| read(port, &sites(), 0, name).unwrap()["queue"].clone();
        let q = queue(b"shop:queues:default");
        assert_eq!((&q["waiting"]["total"], q["names"].as_array().unwrap().len()), (&json!(3), 4));
        assert_eq!(q["later"]["jobs"][0]["due"], 1798705000);
        assert_eq!(q["running"]["jobs"][0]["data"]["rows"][0], json!(["order", "4"]));
        assert_eq!(queue(b"shop:queues:default:notify"), q, "by any of its names");

        let rid = |name: &[u8], job: Option<&[u8]>| delete(port, &sites(), 0, name, job.map(job_id).as_deref());
        let left = || {
            let held = data.lock().unwrap();
            let size = |end: &str| match held.get(&(0, format!("shop:queues:default{end}").into_bytes())) {
                Some((Held::List(l), _)) => l.len(),
                Some((Held::Scores(l), _)) => l.len(),
                _ => 0,
            };
            [size(""), size(":notify"), size(":delayed"), size(":reserved")]
        };
        assert!(rid(b"shop:queues:default", None).is_err(), "a whole queue");
        assert!(rid(b"shop:queues:default", Some(&two)).unwrap());
        assert_eq!(left(), [2, 2, 1, 1], "with the entry that would wake a worker");
        assert!(!rid(b"shop:queues:default", Some(&two)).unwrap(), "a worker, or a click before, was faster");
        assert!(rid(b"shop:queues:default", Some(&one)).unwrap());
        assert_eq!(left(), [1, 1, 1, 1], "one of two that are the same");
        assert!(rid(b"shop:queues:default", Some(&later)).unwrap());
        assert_eq!(left(), [1, 1, 0, 1]);
        assert!(!rid(b"shop:queues:default", Some(&payload(4, ""))).unwrap(), "one that runs");
        one.push(b' ');
        assert!(!rid(b"shop:queues:default", Some(&one)).unwrap());
        assert_eq!(left(), [1, 1, 0, 1]);
    }

    #[test]
    fn a_deletion_takes_one_name_and_no_other() {
        let (binary, near) = (b"blog:\xff\x00\r\n", b"blog:\xff\x00\r");
        let (port, data) =
            valkey([(2, binary, text(b"x"), -1), (2, near, text(b"x"), -1), (0, binary, text(b"x"), -1)]);
        assert!(delete(port, &sites(), 2, binary, None).unwrap());
        let left: Vec<_> = data.lock().unwrap().keys().cloned().collect();
        assert_eq!(left, [(0, binary.to_vec()), (2, near.to_vec())]);
        assert!(!delete(port, &sites(), 2, binary, None).unwrap(), "gone already");
        assert!(delete(port, &sites(), 0, binary, Some("ab")).is_err(), "it is no queue");
    }
}
