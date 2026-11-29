//! The database's columns, all of them, and no name that could hold anything about a person.

use crate::common::{Site, TODAY, body, code};

const COLUMNS: [(&str, &str); 17] = [
    ("log", "position"),
    ("log", "tag"),
    ("log", "day"),
    ("meta", "only"),
    ("meta", "version"),
    ("meta", "origin"),
    ("meta", "seals"),
    ("meta", "exported"),
    ("meta", "installed"),
    ("meta", "installed_day"),
    ("meta", "installed_size"),
    ("meta", "installed_root"),
    ("pow_seen", "day"),
    ("pow_seen", "digest"),
    ("tags", "tag"),
    ("tags", "count"),
    ("tags", "first_day"),
];
const NEVER: [&str; 22] = [
    "ip", "addr", "agent", "cookie", "code", "account", "user", "host", "session", "email", "name",
    "referer", "token", "country", "geo", "time", "stamp", "hour", "minute", "second", "device",
    "header",
];

#[test]
fn every_column_is_listed_and_none_is_personal() {
    let site = Site::new();
    let db = site.sql();
    let mut statement = db
        .prepare(
            "SELECT m.name, c.name FROM sqlite_schema m, pragma_table_info(m.name) c
             WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%' ORDER BY m.name, c.cid",
        )
        .expect("a query");
    let found: Vec<(String, String)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("rows")
        .map(|row| row.expect("a row"))
        .collect();
    let listed: Vec<(String, String)> = COLUMNS
        .iter()
        .map(|(t, c)| ((*t).to_owned(), (*c).to_owned()))
        .collect();
    assert_eq!(found, listed);
    for (table, column) in COLUMNS {
        for part in column.split('_').chain(table.split('_')) {
            assert!(!NEVER.contains(&part), "{table}.{column}");
        }
    }
}

// The bytes on disk after a registration: T, and never the code or the request's headers.
#[test]
fn nothing_of_the_request_reaches_the_disk() {
    let site = Site::new();
    let code = code(3);
    let request = axum::http::Request::post("/v1/register")
        .header("content-type", "application/json")
        .header("user-agent", "agent-marker-value")
        .header("cookie", "cookie-marker-value")
        .header("x-forwarded-for", "203.0.113.77")
        .body(axum::body::Body::from(body(&code, TODAY, 0)))
        .expect("a request");
    assert_eq!(site.send(request).status, 200);
    let tag = crate::common::tag(&code).0;
    let mut tag_found = false;
    let mut waiting = vec![site.data()];
    while let Some(dir) = waiting.pop() {
        for item in std::fs::read_dir(dir).expect("listed") {
            let path = item.expect("one").path();
            if path.is_dir() {
                waiting.push(path);
                continue;
            }
            let bytes = std::fs::read(&path).expect("read");
            let holds = |text: &[u8]| bytes.windows(text.len()).any(|w| w == text);
            tag_found |= holds(&tag);
            for never in [
                code.as_bytes(),
                b"agent-marker",
                b"cookie-marker",
                b"203.0.113.77",
            ] {
                assert!(!holds(never), "{path:?}");
            }
        }
    }
    assert!(tag_found);
}
