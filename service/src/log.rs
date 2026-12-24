//! One JSON object per line: route pattern, status, time and ids. Never an address, a name, a file name,
//! a note or a token.

use serde_json::{json, Value};

use crate::sponsor::now;

pub fn line(kind: &str, mut fields: Value) {
    fields["t"] = json!(now());
    fields["kind"] = json!(kind);
    println!("{fields}");
}

/// Something of ours that failed. Mail addresses that an error text might carry are removed.
pub fn problem(what: &str, message: &str) {
    let clean: Vec<&str> =
        message.split_whitespace().map(|w| if w.contains('@') { "(address)" } else { w }).collect();
    line("problem", json!({"what": what, "error": clean.join(" ")}));
}
