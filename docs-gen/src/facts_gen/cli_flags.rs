// SPDX-License-Identifier: blessing
//! `cli-flags` fact: render the `fila` clap command tree as stable Markdown.
//! Each command becomes a heading with its about text and an options table
//! (short, long, value placeholder, description, default).

use clap::Command;

const MAX_DEPTH: usize = 8;

/// Render the command tree rooted at `cmd` as Markdown. The root becomes a
/// `## <name>` heading; subcommands nest one `#` deeper per level.
pub fn render(cmd: &Command) -> String {
    let mut out = String::new();
    render_cmd(cmd, 0, "", &mut out);
    out.trim_end().to_string()
}

/// Heading + options table for one command, then recurse into subcommands.
/// `prefix` is the parent's full command path.
fn render_cmd(cmd: &Command, depth: usize, prefix: &str, out: &mut String) {
    if depth > MAX_DEPTH {
        out.push_str(&format!("{prefix}: (nested beyond depth {MAX_DEPTH})\n\n"));
        return;
    }
    let name = full_name(cmd);
    let path = if depth == 0 {
        name.clone()
    } else {
        format!("{prefix} {name}")
    };
    out.push_str(&format!("{} `{path}`\n\n", "#".repeat(depth + 2)));
    let about = cmd
        .get_about()
        .or_else(|| cmd.get_long_about())
        .unwrap_or_default();
    let about = about.to_string();
    if !about.is_empty() {
        out.push_str(&about);
        out.push_str("\n\n");
    }
    options_table(cmd, out);
    for sub in cmd.get_subcommands() {
        // clap's synthetic `help` subcommand adds no documentation value.
        if sub.get_name() == "help" {
            continue;
        }
        render_cmd(sub, depth + 1, &path, out);
    }
}

/// Command name as clap knows it (`get_display_name` includes parents).
fn full_name(cmd: &Command) -> String {
    cmd.get_name().to_string()
}

/// Markdown table of every option on this command (help/version excluded).
fn options_table(cmd: &Command, out: &mut String) {
    let mut rows: Vec<(String, String, String, String)> = Vec::new();
    for arg in cmd.get_arguments() {
        let long = arg.get_long().map(str::to_string);
        if long.is_none() && arg.get_short().is_none() {
            // Positional: document under its value name.
            let name = arg.get_id().as_str().to_string();
            rows.push((
                name.clone(),
                "`<positional>`".to_string(),
                positional_help(arg),
                "-".into(),
            ));
            continue;
        }
        if arg.get_long() == Some("help") || arg.get_long() == Some("version") {
            continue;
        }
        let short = arg
            .get_short()
            .map(|c| format!("`-{c}`"))
            .unwrap_or_default();
        let long = long.map(|l| format!("`--{l}`")).unwrap_or_default();
        let mut flag = vec![short, long]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        let takes_value = arg.get_num_args().is_some_and(|n| n.min_values() > 0);
        if takes_value {
            let val = arg
                .get_value_names()
                .and_then(|v| v.first().map(|s| s.to_string()))
                .unwrap_or_else(|| "VALUE".to_string());
            flag.push_str(&format!(" <{val}>"));
        }
        let help = arg
            .get_help()
            .or_else(|| arg.get_long_help())
            .unwrap_or_default();
        let default = arg
            .get_default_values()
            .first()
            .map(|v| format!("`{}`", v.to_string_lossy()))
            .unwrap_or_else(|| "-".to_string());
        rows.push((flag, String::new(), help.to_string(), default));
    }
    if rows.is_empty() {
        return;
    }
    out.push_str("| Option | Description | Default |\n| ------ | ----------- | ------- |\n");
    for (flag, _, help, default) in rows {
        out.push_str(&format!("| {flag} | {} | {default} |\n", md_escape(&help)));
    }
    out.push('\n');
}

/// Positional args carry their description in the doc comment too.
fn positional_help(arg: &clap::Arg) -> String {
    arg.get_help()
        .or_else(|| arg.get_long_help())
        .map(|h| h.to_string())
        .unwrap_or_default()
}

/// Escape pipes and newlines so table cells stay valid Markdown.
fn md_escape(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

#[cfg(test)]
mod tests {
    use super::render;
    use clap::{Args, CommandFactory, Parser};

    #[derive(Parser)]
    #[command(name = "demo")]
    struct Demo {
        /// Something to look at
        target: String,
        #[command(subcommand)]
        action: Act,
    }

    #[derive(clap::Subcommand)]
    enum Act {
        /// Do the thing
        Do(DoArgs),
    }

    #[derive(Args)]
    struct DoArgs {
        /// How many times (default 1)
        #[arg(short, long, default_value = "1")]
        count: usize,
    }

    #[test]
    fn renders_heading_about_and_option_table() {
        let md = render(&Demo::command());
        assert!(md.contains("## `demo`"));
        assert!(md.contains("### `demo do`"), "{md}");
        assert!(md.contains("Do the thing"));
        assert!(
            md.contains("| `-c`, `--count` | How many times (default 1) | `1` |"),
            "{md}"
        );
        assert!(md.contains("| target | Something to look at | - |"), "{md}");
    }

    #[test]
    fn skips_help_subcommand_and_bounds_depth() {
        let md = render(&Demo::command());
        assert!(!md.contains("`demo help`"), "{md}");
        assert!(!md.contains("beyond depth"));
    }
}
