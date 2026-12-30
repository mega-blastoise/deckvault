/// End-to-end integration tests via stdio transport.
///
/// Each test spawns the compiled binary, sends JSON-RPC over stdin,
/// and reads the response from stdout. The DATABASE_PATH env var is set
/// to the tcg-data fixture cut by tests/fixtures/build_fixture.py.
use std::io::Write;
use std::process::{Command, Stdio};

const DB_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/tcg-data-mini.sqlite3.db"
);

/// Build the binary once via `cargo build` before running tests.
/// In CI this is guaranteed; locally it ensures the binary is fresh.
fn binary_path() -> std::path::PathBuf {
    let mut path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("target/debug/pokemon-mcp-server");
    path
}

struct McpProcess {
    child: std::process::Child,
}

impl McpProcess {
    fn spawn() -> Self {
        let child = Command::new(binary_path())
            .arg("--transport")
            .arg("stdio")
            .env("DATABASE_PATH", DB_PATH)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("Failed to spawn mcp server binary. Run `cargo build` first.");
        McpProcess { child }
    }

    fn send(&mut self, msg: &str) -> String {
        let stdin = self.child.stdin.as_mut().unwrap();
        writeln!(stdin, "{msg}").unwrap();
        stdin.flush().unwrap();

        // Read one response line
        use std::io::BufRead;
        let stdout = self.child.stdout.as_mut().unwrap();
        let mut reader = std::io::BufReader::new(stdout);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        line.trim().to_string()
    }
}

impl Drop for McpProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// ── initialize ───────────────────────────────────────────────────────────────

#[test]
fn initialize_returns_protocol_version() {
    let mut proc = McpProcess::spawn();
    let response = proc.send(
        r#"{"jsonrpc":"2.0","method":"initialize","id":1,"params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"0.1"}}}"#,
    );
    let json: serde_json::Value = serde_json::from_str(&response).unwrap();
    assert_eq!(json["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(json["id"], 1);
}

// ── ping ─────────────────────────────────────────────────────────────────────

#[test]
fn ping_returns_empty_object() {
    let mut proc = McpProcess::spawn();
    let response = proc.send(r#"{"jsonrpc":"2.0","method":"ping","id":2}"#);
    let json: serde_json::Value = serde_json::from_str(&response).unwrap();
    assert_eq!(json["result"], serde_json::json!({}));
    assert_eq!(json["id"], 2);
}

// ── tools/list ───────────────────────────────────────────────────────────────

#[test]
fn tools_list_returns_all_pokemon_tools() {
    let mut proc = McpProcess::spawn();
    let response = proc.send(r#"{"jsonrpc":"2.0","method":"tools/list","id":3}"#);
    let json: serde_json::Value = serde_json::from_str(&response).unwrap();
    let tools = json["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 10, "expected exactly 10 tools, got {}", tools.len());

    let names: Vec<&str> = tools
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(names.contains(&"search_cards"), "missing search_cards");
    assert!(names.contains(&"get_card_by_id"), "missing get_card_by_id");
    assert!(names.contains(&"list_sets"), "missing list_sets");
    assert!(names.contains(&"get_set_cards"), "missing get_set_cards");
    assert!(names.contains(&"compare_cards"), "missing compare_cards");
    assert!(names.contains(&"get_price_info"), "missing get_price_info");
    assert!(names.contains(&"load_deck"), "missing load_deck");
    assert!(names.contains(&"validate_deck"), "missing validate_deck");
    assert!(names.contains(&"import_decklist"), "missing import_decklist");
    assert!(
        names.contains(&"analyze_deck_probability"),
        "missing analyze_deck_probability"
    );
}

#[test]
fn tools_list_annotates_every_tool() {
    let mut proc = McpProcess::spawn();
    let response = proc.send(r#"{"jsonrpc":"2.0","method":"tools/list","id":3}"#);
    let json: serde_json::Value = serde_json::from_str(&response).unwrap();
    let tools = json["result"]["tools"].as_array().unwrap();
    assert!(!tools.is_empty());

    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        let annotations = &tool["annotations"];
        assert_eq!(annotations["readOnlyHint"], true, "{name} readOnlyHint");
        assert_eq!(annotations["destructiveHint"], false, "{name} destructiveHint");
        assert_eq!(annotations["idempotentHint"], true, "{name} idempotentHint");
        assert_eq!(
            annotations["openWorldHint"],
            name == "get_price_info",
            "{name} openWorldHint"
        );
    }
}

// ── tools/call search_cards ──────────────────────────────────────────────────

#[test]
fn tools_call_search_cards_returns_card_data() {
    let mut proc = McpProcess::spawn();
    let response = proc.send(
        r#"{"jsonrpc":"2.0","method":"tools/call","id":4,"params":{"name":"search_cards","arguments":{"query":"Charizard","limit":3}}}"#,
    );
    let json: serde_json::Value = serde_json::from_str(&response).unwrap();
    // No JSON-RPC error
    assert!(json.get("error").is_none(), "unexpected error: {json}");
    let content = &json["result"]["content"];
    assert!(content.is_array());
    let text = content[0]["text"].as_str().unwrap();
    // Should contain card data
    assert!(
        text.contains("Charizard") || text.contains("Found"),
        "unexpected content: {text}"
    );
}

// ── unknown method ───────────────────────────────────────────────────────────

#[test]
fn unknown_method_returns_method_not_found_error() {
    let mut proc = McpProcess::spawn();
    let response = proc.send(r#"{"jsonrpc":"2.0","method":"no_such_method","id":5}"#);
    let json: serde_json::Value = serde_json::from_str(&response).unwrap();
    assert_eq!(json["error"]["code"], -32601);
}

// ── malformed JSON ───────────────────────────────────────────────────────────

#[test]
fn malformed_json_returns_parse_error() {
    let mut proc = McpProcess::spawn();
    let response = proc.send(r#"{ this is not valid json "#);
    let json: serde_json::Value = serde_json::from_str(&response).unwrap();
    assert_eq!(json["error"]["code"], -32700);
}

// ── notification produces no response ────────────────────────────────────────

#[test]
fn notification_without_id_produces_no_response_then_next_request_works() {
    let mut proc = McpProcess::spawn();
    // Send a notification (no id), then a ping with id
    // The notification should produce NO stdout line; the ping should be the first response
    let stdin = proc.child.stdin.as_mut().unwrap();
    writeln!(stdin, r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#).unwrap();
    writeln!(stdin, r#"{{"jsonrpc":"2.0","method":"ping","id":99}}"#).unwrap();
    stdin.flush().unwrap();

    use std::io::BufRead;
    let stdout = proc.child.stdout.as_mut().unwrap();
    let mut reader = std::io::BufReader::new(stdout);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let json: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
    // The first (and only) response should be the ping
    assert_eq!(json["id"], 99, "expected ping response, got: {json}");
    assert_eq!(json["result"], serde_json::json!({}));
}

// ── Standard legality ────────────────────────────────────────────────────────
//
// Regulation marks only exist from Sword & Shield onward, so a blank mark means
// "printed before marks existed", not "exempt". Both the search filter and the
// deck validator used to read a blank mark as legal, which let the entire
// 1999-2019 back catalogue through. Basic Energy is the one genuine exemption
// and is identified by supertype/subtype rather than by its blank mark.

/// `ex2-88` Rare Candy (2003, no mark) vs `me1-125` Rare Candy (mark I).
#[test]
fn search_cards_standard_only_excludes_cards_printed_before_regulation_marks() {
    let mut proc = McpProcess::spawn();
    let response = proc.send(
        r#"{"jsonrpc":"2.0","method":"tools/call","id":10,"params":{"name":"search_cards","arguments":{"query":"Rare Candy","limit":50,"standard_only":true,"format":"json"}}}"#,
    );
    let json: serde_json::Value = serde_json::from_str(&response).unwrap();
    let text = json["result"]["content"][0]["text"].as_str().unwrap();
    let cards: Vec<serde_json::Value> = serde_json::from_str(text).unwrap();

    assert!(!cards.is_empty(), "expected at least one Standard Rare Candy");
    for card in &cards {
        let mark = card["regulationMark"].as_str().unwrap_or("");
        assert!(
            matches!(mark, "H" | "I" | "J"),
            "{} leaked past standard_only with mark {mark:?}",
            card["id"]
        );
    }
}

#[test]
fn search_cards_without_standard_only_still_returns_old_printings() {
    let mut proc = McpProcess::spawn();
    let response = proc.send(
        r#"{"jsonrpc":"2.0","method":"tools/call","id":11,"params":{"name":"search_cards","arguments":{"query":"Rare Candy","limit":50,"format":"json"}}}"#,
    );
    let json: serde_json::Value = serde_json::from_str(&response).unwrap();
    let text = json["result"]["content"][0]["text"].as_str().unwrap();
    let cards: Vec<serde_json::Value> = serde_json::from_str(text).unwrap();
    assert!(
        cards.iter().any(|c| c["id"] == "ex2-88"),
        "unfiltered search should still reach the back catalogue"
    );
}

#[test]
fn search_cards_standard_only_keeps_basic_energy() {
    let mut proc = McpProcess::spawn();
    let response = proc.send(
        r#"{"jsonrpc":"2.0","method":"tools/call","id":12,"params":{"name":"search_cards","arguments":{"query":"Basic Fire Energy","limit":50,"standard_only":true,"format":"json"}}}"#,
    );
    let json: serde_json::Value = serde_json::from_str(&response).unwrap();
    let text = json["result"]["content"][0]["text"].as_str().unwrap();
    let cards: Vec<serde_json::Value> = serde_json::from_str(text).unwrap();
    assert!(
        cards.iter().any(|c| c["id"] == "sve-2"),
        "Basic Energy has no regulation mark but is always legal"
    );
}

#[test]
fn validate_deck_flags_unmarked_cards_but_not_basic_energy() {
    let path = std::env::temp_dir().join(format!("johto-legality-{}.toml", std::process::id()));
    std::fs::write(
        &path,
        r#"name = "legality fixture"
format = "standard"
regulation_marks = ["H", "I", "J"]

[[cards]]
id = "ex2-86"
quantity = 4

[[cards]]
id = "me1-125"
quantity = 4

[[cards]]
id = "sve-2"
quantity = 52
"#,
    )
    .unwrap();

    let mut proc = McpProcess::spawn();
    let response = proc.send(&format!(
        r#"{{"jsonrpc":"2.0","method":"tools/call","id":13,"params":{{"name":"validate_deck","arguments":{{"path":"{}"}}}}}}"#,
        path.display()
    ));
    let _ = std::fs::remove_file(&path);

    let json: serde_json::Value = serde_json::from_str(&response).unwrap();
    let text = json["result"]["content"][0]["text"].as_str().unwrap();
    let report: serde_json::Value = serde_json::from_str(text).unwrap();
    let flagged: Vec<&str> = report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["rule"] == "LEGALITY")
        .filter_map(|v| v["cardId"].as_str())
        .collect();

    assert!(
        flagged.contains(&"ex2-86"),
        "a 2003 printing with no mark and no H/I/J reprint is not Standard legal: {flagged:?}"
    );
    assert!(!flagged.contains(&"me1-125"), "mark I is legal: {flagged:?}");
    assert!(
        !flagged.contains(&"sve-2"),
        "Basic Energy is always legal: {flagged:?}"
    );
}

/// Validate an inline TOML deck through the stdio server and return the report.
fn validate_toml(tag: &str, toml: &str) -> serde_json::Value {
    let path = std::env::temp_dir().join(format!("johto-{tag}-{}.toml", std::process::id()));
    std::fs::write(&path, toml).unwrap();
    let mut proc = McpProcess::spawn();
    let response = proc.send(&format!(
        r#"{{"jsonrpc":"2.0","method":"tools/call","id":21,"params":{{"name":"validate_deck","arguments":{{"path":"{}"}}}}}}"#,
        path.display()
    ));
    let _ = std::fs::remove_file(&path);
    let json: serde_json::Value = serde_json::from_str(&response).unwrap();
    let text = json["result"]["content"][0]["text"].as_str().unwrap().to_string();
    serde_json::from_str(&text).unwrap()
}

fn rules(report: &serde_json::Value) -> Vec<String> {
    report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v["rule"].as_str().map(str::to_string))
        .collect()
}

#[test]
fn validate_deck_applies_reprint_rule_to_old_printings() {
    // ex2-88 is the 2003 Rare Candy (no mark); Rare Candy has an I-mark reprint (me1-125).
    let report = validate_toml(
        "reprint",
        r#"name = "reprint fixture"
format = "standard"
regulation_marks = ["H", "I", "J"]

[[cards]]
id = "ex2-88"
quantity = 2

[[cards]]
id = "me1-125"
quantity = 2

[[cards]]
id = "sve-2"
quantity = 56
"#,
    );
    let flagged: Vec<&str> = report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["rule"] == "LEGALITY")
        .filter_map(|v| v["cardId"].as_str())
        .collect();
    assert!(!flagged.contains(&"ex2-88"), "same-name H/I/J reprint makes it legal: {flagged:?}");
}

#[test]
fn validate_deck_counts_copies_by_name_across_printings() {
    // 3 + 2 Rare Candy across two printings = 5 copies of one name → R4.
    let report = validate_toml(
        "copies",
        r#"name = "copies fixture"
format = "standard"
regulation_marks = ["H", "I", "J"]

[[cards]]
id = "me1-125"
quantity = 3

[[cards]]
id = "me1-175"
quantity = 2

[[cards]]
id = "sve-2"
quantity = 55
"#,
    );
    assert!(rules(&report).contains(&"R4".to_string()), "{report}");
    assert!(rules(&report).contains(&"R7".to_string()), "no Basic Pokémon → R7: {report}");
}

#[test]
fn validate_deck_allows_at_most_one_ace_spec() {
    let report = validate_toml(
        "acespec",
        r#"name = "ace spec fixture"
format = "standard"
regulation_marks = ["H", "I", "J"]

[[cards]]
id = "sv5-141"
quantity = 1

[[cards]]
id = "sv5-152"
quantity = 1

[[cards]]
id = "sve-2"
quantity = 58
"#,
    );
    assert!(rules(&report).contains(&"R8".to_string()), "two ACE SPECs → R8: {report}");
}

// ── step 3: prompts, import_decklist, inline decks ──────────────────────────

/// Send one JSON-RPC request built with serde_json and return the parsed response.
fn rpc(method: &str, params: serde_json::Value) -> serde_json::Value {
    let mut proc = McpProcess::spawn();
    let msg = serde_json::json!({ "jsonrpc": "2.0", "id": 99, "method": method, "params": params });
    serde_json::from_str(&proc.send(&msg.to_string())).unwrap()
}

/// Call a tool and parse its JSON text content.
fn tool(name: &str, arguments: serde_json::Value) -> (bool, serde_json::Value) {
    let res = rpc("tools/call", serde_json::json!({ "name": name, "arguments": arguments }));
    let result = &res["result"];
    let text = result["content"][0]["text"].as_str().unwrap().to_string();
    let is_error = result["isError"].as_bool().unwrap_or(false);
    (is_error, serde_json::from_str(&text).unwrap_or(serde_json::Value::String(text)))
}

#[test]
fn initialize_advertises_prompts_and_deck_coach_is_served() {
    let init = rpc(
        "initialize",
        serde_json::json!({"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"t","version":"0"}}),
    );
    assert!(init["result"]["capabilities"]["prompts"].is_object(), "{init}");

    let list = rpc("prompts/list", serde_json::json!({}));
    assert_eq!(list["result"]["prompts"][0]["name"], "deck_coach");

    let got = rpc("prompts/get", serde_json::json!({ "name": "deck_coach" }));
    let text = got["result"]["messages"][0]["content"]["text"].as_str().unwrap();
    assert!(text.contains("Regulation marks H, I, J are legal"), "rules present");
    assert!(text.contains("Never recommend"), "rotated-card guard present");
    assert!(!text.contains("Session deck"), "no deck section without an argument");

    let seeded = rpc(
        "prompts/get",
        serde_json::json!({ "name": "deck_coach", "arguments": { "decklist": "4 Rare Candy" } }),
    );
    let text = seeded["result"]["messages"][0]["content"]["text"].as_str().unwrap();
    assert!(text.contains("## Session deck") && text.contains("4 Rare Candy"));

    let unknown = rpc("prompts/get", serde_json::json!({ "name": "nope" }));
    assert!(unknown["error"].is_object(), "unknown prompt is a JSON-RPC error: {unknown}");
}

#[test]
fn import_decklist_resolves_ptcgl_lines_and_reports_every_problem() {
    let list = "Pokémon: 1\n1 Mew ex 30C 66\n\nTrainer: 2\n3 Boss's Orders PAL 172\n4 Rare Candy\n\n\
                Energy: 1\n2 Basic {R} Energy MEE 2\nthis is not a card line\n\nTotal Cards: 10";
    let (is_error, body) = tool("import_decklist", serde_json::json!({ "decklist": list, "name": "t" }));
    assert!(!is_error, "{body}");
    let lines = body["lines"].as_array().unwrap();
    let by_raw = |needle: &str| lines.iter().find(|l| l["raw"].as_str().unwrap().contains(needle)).unwrap();

    // "30C" is shared by me55 and me55c; the name picks me55.
    assert_eq!(by_raw("Mew ex")["cardId"], "me55-66");
    assert_eq!(by_raw("Mew ex")["resolution"], "exact");
    // PAL Boss's Orders is printed "(Ghetsis)", mark G; legal via the I-mark reprint.
    let boss = by_raw("Boss's Orders");
    assert_eq!(boss["cardId"], "sv2-172");
    assert!(boss["problem"].is_null() && boss["warning"].as_str().unwrap().contains("reprint"), "{boss}");
    // Name-only → newest Standard-legal printing.
    let candy = by_raw("Rare Candy");
    assert_eq!(candy["resolution"], "by_name");
    assert!(["I", "J", "H"].contains(&candy["regulationMark"].as_str().unwrap()), "{candy}");
    // PTCGL energy symbol + an energy set the data lacks → resolved by name, no warning.
    let energy = by_raw("Energy MEE");
    assert_eq!(energy["resolvedName"], "Basic Fire Energy");
    assert!(energy["warning"].is_null(), "{energy}");
    // Garbage is reported, never dropped.
    let junk = by_raw("not a card line");
    assert!(junk["cardId"].is_null() && junk["problem"].is_string());
    assert_eq!(body["unresolvedLines"], 1);
    assert_eq!(body["totalCards"], 10);
    assert!(body["toml"].as_str().unwrap().contains("id = \"me55-66\""));
    // Headers are not cards.
    assert!(!lines.iter().any(|l| l["name"] == "Pokémon" || l["name"] == "Total Cards"));
}

#[test]
fn deck_tools_accept_inline_decks_and_apply_the_parenthetical_name_rule() {
    // 3 Boss's Orders (Ghetsis) + 2 Boss's Orders = 5 copies of one name → R4,
    // and the G-mark Ghetsis printing is legal through the reprint.
    let deck = serde_json::json!({ "cards": [
        { "id": "sv2-172", "quantity": 3 },
        { "id": "me1-114", "quantity": 2 },
        { "id": "me1-104", "quantity": 4 },
        { "id": "sve-2", "quantity": 51 }
    ]});
    let (is_error, report) = tool("validate_deck", serde_json::json!({ "deck": deck }));
    assert!(!is_error, "{report}");
    assert!(rules(&report).contains(&"R4".to_string()), "{report}");
    assert!(!rules(&report).contains(&"LEGALITY".to_string()), "{report}");

    let (is_error, loaded) = tool("load_deck", serde_json::json!({ "deck": deck }));
    assert!(!is_error);
    assert_eq!(loaded["totalCards"], 60);
    assert_eq!(loaded["name"], "Inline deck");

    let (is_error, odds) = tool("analyze_deck_probability", serde_json::json!({ "deck": deck }));
    assert!(!is_error, "{odds}");
    assert_eq!(odds["deckSize"], 60);
}

#[test]
fn deck_tools_reject_ambiguous_or_unresolvable_input() {
    let (is_error, msg) = tool("validate_deck", serde_json::json!({}));
    assert!(is_error && msg.as_str().unwrap().contains("exactly one of"), "{msg}");

    let (is_error, msg) = tool(
        "validate_deck",
        serde_json::json!({ "decklist": "4 Rare Candy\n2 Totally Made Up Card" }),
    );
    assert!(is_error, "{msg}");
    assert!(msg.as_str().unwrap().contains("Totally Made Up Card"), "names the bad line: {msg}");
}

// ── shared decklist conformance ──────────────────────────────────────────────

/// Runs the resolution contract shared with `@johto-ai/decklist`
/// (pokemon-tcg-client packages/decklist/conformance/cases.json, vendored as
/// tests/fixtures/decklist-conformance.json). A line counts as resolved to its
/// printing only when the resolution is "exact"; anything else is by name.
#[test]
fn import_decklist_passes_shared_conformance_cases() {
    let raw = include_str!("fixtures/decklist-conformance.json");
    let spec: serde_json::Value = serde_json::from_str(raw).unwrap();
    let mut failures = Vec::new();
    for case in spec["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        let (is_error, body) = tool("import_decklist", serde_json::json!({ "decklist": case["list"], "name": id }));
        let lines = body["lines"].as_array().map(Vec::as_slice).unwrap_or_default();
        if is_error || lines.len() != 1 {
            failures.push(format!("{id}: expected one card line, got {body}"));
            continue;
        }
        let line = &lines[0];
        let card_id = match (&case["cardId"], line["resolution"].as_str()) {
            (serde_json::Value::String(s), _) if s == "*" => serde_json::json!("*"),
            (_, Some("exact")) => line["cardId"].clone(),
            _ => serde_json::Value::Null,
        };
        if card_id != case["cardId"] || line["resolvedName"] != case["name"] {
            failures.push(format!(
                "{id}: expected {} / {}, got {card_id} / {} ({})",
                case["cardId"], case["name"], line["resolvedName"], line["resolution"]
            ));
        }
    }
    assert!(failures.is_empty(), "conformance failures:\n{}", failures.join("\n"));
}
