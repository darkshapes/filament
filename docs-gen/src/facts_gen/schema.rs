// SPDX-License-Identifier: blessing
//! `schema-versions` fact: scan `fila-hash/src/schema.rs` for documented
//! `pub const` items and render a Markdown table (constant, value, doc).

use std::path::Path;

/// The single source of truth for workspace schema constants.
const SCHEMA_RS: &str = "fila-hash/src/schema.rs";

/// One documented constant: name, literal value, doc comment body.
#[derive(Debug, PartialEq, Eq)]
pub struct SchemaConst {
    pub name: String,
    pub value: String,
    pub doc: String,
}

/// Scan `text` for `pub const NAME: TYPE = LITERAL;` with a `///` doc block.
pub fn scan_text(text: &str) -> Vec<SchemaConst> {
    let mut out = Vec::new();
    let mut doc: Vec<String> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(body) = trimmed.strip_prefix("///") {
            doc.push(body.trim().to_string());
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("pub const ") else {
            doc.clear();
            continue;
        };
        let Some((head, tail)) = rest.split_once('=') else {
            doc.clear();
            continue;
        };
        // Undocumented constants are skipped: the fact documents contracts.
        if doc.is_empty() {
            continue;
        }
        let name = head.split(':').next().unwrap_or("").trim().to_string();
        let value = tail.split(';').next().unwrap_or("").trim().to_string();
        out.push(SchemaConst {
            name,
            value,
            doc: doc.join(" "),
        });
        doc.clear();
    }
    out
}

/// Scan `root`'s schema.rs and render the `schema-versions` fact body.
pub fn render(root: &Path) -> anyhow::Result<String> {
    let path = root.join(SCHEMA_RS);
    let text =
        std::fs::read_to_string(&path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    let consts = scan_text(&text);
    if consts.is_empty() {
        anyhow::bail!("{SCHEMA_RS}: no documented `pub const` items found");
    }
    Ok(render_table(&consts))
}

/// Markdown table of schema constants.
pub fn render_table(consts: &[SchemaConst]) -> String {
    let mut out =
        String::from("| Constant | Value | Description |\n| -------- | ----- | ----------- |\n");
    for c in consts {
        out.push_str(&format!(
            "| `{}` | `{}` | {} |\n",
            c.name,
            c.value.replace('|', "\\|"),
            c.doc.replace('|', "\\|")
        ));
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::{render_table, scan_text};

    #[test]
    fn extracts_documented_consts() {
        let text = "//! module doc\n\n\
            /// `fila.toml` schema version.\n\
            /// Spans lines.\n\
            pub const CONFIG_SCHEMA_VERSION: &str = \"3.0\";\n\n\
            /// Documented.\n\
            pub const DOC_VERSION: u32 = 1;\n";
        let got = scan_text(text);
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[0].name, "CONFIG_SCHEMA_VERSION");
        assert_eq!(got[0].value, "\"3.0\"");
        assert_eq!(got[0].doc, "`fila.toml` schema version. Spans lines.");
        assert_eq!(got[1].name, "DOC_VERSION");
    }

    #[test]
    fn undocumented_consts_are_skipped() {
        let text = "pub const UNDOCUMENTED: u32 = 9;\n/// Documented.\npub const OK: u32 = 1;\n";
        let got = scan_text(text);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].name, "OK");
    }

    #[test]
    fn table_renders_rows() {
        let consts = vec![super::SchemaConst {
            name: "X".into(),
            value: "1".into(),
            doc: "does things".into(),
        }];
        assert!(render_table(&consts).contains("| `X` | `1` | does things |"));
    }
}
