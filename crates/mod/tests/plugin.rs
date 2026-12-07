//! The Claude Code plugin `mc` this repository serves as a marketplace, and
//! its `mod-new` skill, which drives the `mod` binary.

use std::fs;
use std::path::{Path, PathBuf};

use clap::CommandFactory;
use mc_mod::cli::Cli;
use serde_json::Value;

const SKILL: &str = "plugins/mc/skills/mod-new/SKILL.md";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    fs::read_to_string(repo().join(relative)).unwrap_or_else(|e| panic!("{relative}: {e}"))
}

fn json(relative: &str) -> Value {
    serde_json::from_str(&read(relative)).unwrap_or_else(|e| panic!("{relative}: {e}"))
}

#[test]
fn the_marketplace_lists_the_plugin() {
    let marketplace = json(".claude-plugin/marketplace.json");
    assert_eq!(marketplace["name"], "mc-cli");
    let plugins = marketplace["plugins"].as_array().unwrap();
    let mc = plugins
        .iter()
        .find(|p| p["name"] == "mc")
        .expect("plugin mc");
    assert_eq!(mc["source"], "./plugins/mc");
    // plugin.json carries the version: Claude Code takes it over the entry's.
    assert!(
        mc.get("version").is_none(),
        "version in the marketplace entry"
    );
}

/// `claude plugin update` delivers a new version only when this string
/// changes: the release commit bumps it with the workspace.
#[test]
fn the_plugin_version_is_the_workspace_version() {
    let plugin = json("plugins/mc/.claude-plugin/plugin.json");
    assert_eq!(plugin["name"], "mc");
    assert_eq!(
        plugin["version"],
        env!("CARGO_PKG_VERSION"),
        "bump plugins/mc/.claude-plugin/plugin.json with the workspace version"
    );
}

#[test]
fn the_skill_has_a_claude_code_frontmatter() {
    let text = read(SKILL);
    let front = text
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .map(|(front, _)| front)
        .expect("no frontmatter");
    assert!(front.contains("name: mod-new\n"), "name");
    let description = front
        .lines()
        .find_map(|l| l.strip_prefix("description: "))
        .expect("no description");
    assert!(description.contains("Use when"), "when to use it");
    assert!(text.contains("$ARGUMENTS"), "arguments");
}

#[test]
fn the_skill_has_no_em_dash() {
    assert!(!read(SKILL).contains('\u{2014}'));
}

/// Every `mod ...` command written in code in the skill names a subcommand
/// and flags that exist, so that the skill cannot drift from the CLI.
#[test]
fn the_skill_only_uses_existing_commands_and_flags() {
    let mut used = Vec::new();
    for code in code_of(&read(SKILL)) {
        for invocation in invocations(&code) {
            used.push(check(&invocation));
        }
    }
    for command in ["init", "port", "setup"] {
        assert!(
            used.iter().any(|c| c == command),
            "`mod {command}` not found in the skill"
        );
    }
}

/// Agents run each command of a skill in a fresh shell: a variable set by one
/// command is gone in the next.
#[test]
fn the_skill_keeps_no_state_in_shell_variables() {
    for code in code_of(&read(SKILL)) {
        let assigns = code
            .split(['&', ';', '|', '('])
            .filter_map(|command| {
                let mut words = command.split_whitespace();
                let first = words.next()?;
                if first == "export" {
                    words.next()
                } else {
                    Some(first)
                }
            })
            .any(|word| {
                word.split_once('=').is_some_and(|(var, _)| {
                    !var.is_empty() && var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                })
            });
        assert!(!assigns, "shell variable set in `{code}`");
    }
}

/// The code of a Markdown text: fenced blocks line by line, then inline spans.
fn code_of(text: &str) -> Vec<String> {
    let mut code = Vec::new();
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            code.push(line.to_owned());
        } else {
            code.extend(line.split('`').skip(1).step_by(2).map(str::to_owned));
        }
    }
    code
}

/// The words after each `mod ` of a code line, up to a shell separator.
fn invocations(code: &str) -> Vec<Vec<String>> {
    let mut found = Vec::new();
    let mut rest = code;
    while let Some(at) = rest.find("mod ") {
        let preceded = rest[..at]
            .chars()
            .last()
            .is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '/' || c == '.');
        rest = &rest[at + "mod ".len()..];
        if preceded {
            continue;
        }
        let end = rest.find(['|', ';', ')', '&', '#']).unwrap_or(rest.len());
        found.push(rest[..end].split_whitespace().map(str::to_owned).collect());
    }
    found
}

/// Checks one invocation against the clap tree; returns the command's name,
/// empty for flags of `mod` itself such as `--version`.
fn check(words: &[String]) -> String {
    let mut root = Cli::command();
    root.build();
    let mut cmd = &root;
    let mut words = words.iter().peekable();
    if let Some(first) = words.peek().filter(|w| !w.starts_with('-')) {
        cmd = cmd
            .find_subcommand(first.as_str())
            .unwrap_or_else(|| panic!("unknown command `mod {first}`"));
        words.next();
    }
    while let Some(next) = words.peek() {
        match cmd.find_subcommand(next.as_str()) {
            Some(sub) => {
                cmd = sub;
                words.next();
            }
            None => break,
        }
    }
    let name = if std::ptr::eq(cmd, &root) {
        String::new()
    } else {
        cmd.get_name().to_owned()
    };
    for word in words {
        let Some(flag) = word.strip_prefix("--") else {
            continue;
        };
        let flag = flag.split('=').next().unwrap();
        let known = cmd
            .get_arguments()
            .chain(root.get_arguments())
            .any(|a| a.get_long() == Some(flag));
        assert!(known, "`mod {name}` has no --{flag}");
    }
    name
}
