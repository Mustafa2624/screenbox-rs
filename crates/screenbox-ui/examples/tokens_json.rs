//! Prints the design-token JSON snapshot.
//!
//! `context/ui-design.md` embeds this exact output and `tests/tokens_snapshot.rs` fails when the two
//! drift, so regenerating the docs is one command:
//!
//!     cargo run --offline -p screenbox-ui --example tokens_json > /tmp/tokens.json
//!
//! With `--fenced` it prints a ```json fenced block ready to paste into Markdown.

use screenbox_ui::tokens::DESIGN_TOKENS;

fn main() {
    let json = serde_json::to_string_pretty(&DESIGN_TOKENS).expect("design tokens are serialisable");
    if std::env::args().any(|arg| arg == "--fenced") {
        println!("```json\n{json}\n```");
    } else {
        println!("{json}");
    }
}
