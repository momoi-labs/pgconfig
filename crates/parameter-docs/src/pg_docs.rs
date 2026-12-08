//! Generates a major version's entry in `pg-docs.yml` from `parameters/<major>`.
//!
//! Existing major version keys in `pg-docs.yml` stay untouched byte for byte
//! (ADR 0004). Each new major version appends its key at the end.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use yaml_rust2::{Yaml, YamlLoader, yaml::Hash};

/// The non-pgbadger parameters pgconfig emits for PostgreSQL 19, sorted by
/// name.
pub const TUNED_PARAMETERS_19: &[&str] = &[
    "checkpoint_completion_target",
    "effective_cache_size",
    "effective_io_concurrency",
    "file_copy_method",
    "io_max_combine_limit",
    "io_max_concurrency",
    "io_max_workers",
    "io_method",
    "listen_addresses",
    "maintenance_io_concurrency",
    "maintenance_work_mem",
    "max_connections",
    "max_parallel_workers",
    "max_parallel_workers_per_gather",
    "max_wal_size",
    "max_worker_processes",
    "min_wal_size",
    "random_page_cost",
    "shared_buffers",
    "wal_buffers",
    "work_mem",
];

/// Renders one major version's `pg-docs.yml` block from `parameters/<version>`,
/// copying `recomendations_conf` for shared parameters from `previous_version`
/// in `pg_docs_yml`.
pub fn render_version(
    parameters_dir: &Path,
    pg_docs_yml: &str,
    version: &str,
    previous_version: &str,
    names: &[&str],
) -> Result<String, String> {
    let documentation = documentation_map(pg_docs_yml)?;
    render_version_with_docs(
        parameters_dir,
        &documentation,
        version,
        previous_version,
        names,
    )
}

fn render_version_with_docs(
    parameters_dir: &Path,
    documentation: &Hash,
    version: &str,
    previous_version: &str,
    names: &[&str],
) -> Result<String, String> {
    let recommendations = previous_recommendations(documentation, previous_version)?;
    let mut out = String::new();
    writeln!(out, "  {version:?}:").unwrap();

    for name in names {
        let path = parameters_dir.join(version).join(format!("{name}.md"));
        let source = fs::read_to_string(&path)
            .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
        let (front_matter, body) = source
            .strip_prefix("---\n")
            .and_then(|rest| rest.split_once("\n---\n"))
            .ok_or_else(|| format!("{} has no front matter", path.display()))?;
        let fields = parse_front_matter(front_matter, &path)?;
        let required = |key: &str| {
            fields
                .get(key)
                .map(String::as_str)
                .ok_or_else(|| format!("{} has no {key}", path.display()))
        };

        let title = required("name")?;
        let short_desc = required("short_desc")?;
        let url = required("url")?;
        let param_type = required("type")?;
        let unit = fields.get("unit").map(String::as_str);
        let default_value = format_value(fields.get("default").map(String::as_str), unit)?;
        let (min_value, max_value) = if param_type == "enum" {
            (String::new(), String::new())
        } else {
            (
                format_value(fields.get("min").map(String::as_str), unit)?,
                format_value(fields.get("max").map(String::as_str), unit)?,
            )
        };
        let conf_url = format!("https://postgresqlco.nf/en/doc/param/{name}/{version}/");
        let recomendations_conf = recommendations.get(*name).map_or("", String::as_str);
        let details = markdown_paragraphs(body);

        writeln!(out, "    {name}:").unwrap();
        writeln!(out, "      title: {title}").unwrap();
        writeln!(out, "      short_desc: {}", quote(short_desc)).unwrap();
        writeln!(out, "      details:").unwrap();
        for paragraph in details {
            writeln!(out, "      - {}", quote(&paragraph)).unwrap();
        }
        writeln!(out, "      url: {url}").unwrap();
        writeln!(out, "      conf_url: {conf_url}").unwrap();
        writeln!(
            out,
            "      recomendations_conf: {}",
            quote(recomendations_conf)
        )
        .unwrap();
        writeln!(out, "      type: {param_type}").unwrap();
        writeln!(out, "      default_value: {}", quote(&default_value)).unwrap();
        writeln!(out, "      min_value: {}", quote(&min_value)).unwrap();
        writeln!(out, "      max_value: {}", quote(&max_value)).unwrap();
    }

    Ok(out)
}

/// Appends `version`'s generated block at the end of `pg_docs_path`, keeping
/// every existing version key byte-for-byte identical (ADR 0004).
///
/// If `version` is already present with identical contents, this is a no-op and
/// later keys are left untouched. If `version` is present with different
/// contents, returns an error without modifying the file.
pub fn write_version(
    parameters_dir: &Path,
    pg_docs_path: &Path,
    version: &str,
    previous_version: &str,
    names: &[&str],
) -> Result<(), String> {
    let existing = fs::read_to_string(pg_docs_path)
        .map_err(|err| format!("cannot read {}: {err}", pg_docs_path.display()))?;
    let documentation = documentation_map(&existing)?;
    let block = render_version_with_docs(
        parameters_dir,
        &documentation,
        version,
        previous_version,
        names,
    )?;

    let mut matches = documentation
        .iter()
        .filter(|(key, _)| version_key_matches(key, version));
    if let Some((_, current)) = matches.next() {
        let generated = documentation_map(&format!("documentation:\n{block}"))?;
        let expected = version_entry(&generated, version)
            .ok_or_else(|| format!("generated block has no {version:?} key"))?;
        if matches.next().is_none() && current == expected {
            return Ok(());
        }
        return Err(format!(
            "{} already contains a different {version:?} key; existing keys are frozen (ADR 0004)",
            pg_docs_path.display()
        ));
    }

    let mut updated = existing;
    if !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(&block);
    fs::write(pg_docs_path, updated)
        .map_err(|err| format!("cannot write {}: {err}", pg_docs_path.display()))
}

fn documentation_map(pg_docs_yml: &str) -> Result<Hash, String> {
    let docs = YamlLoader::load_from_str(pg_docs_yml)
        .map_err(|err| format!("cannot parse pg-docs.yml: {err}"))?;
    let root = docs.first().ok_or("pg-docs.yml is empty")?;
    let Some(documentation) = root["documentation"].as_hash() else {
        return Err("pg-docs.yml has no documentation mapping".to_string());
    };
    Ok(documentation.clone())
}

fn version_key_matches(key: &Yaml, version: &str) -> bool {
    match key {
        Yaml::String(text) | Yaml::Real(text) => text == version,
        Yaml::Integer(number) => number.to_string() == version,
        _ => false,
    }
}

fn version_entry<'a>(documentation: &'a Hash, version: &str) -> Option<&'a Yaml> {
    documentation
        .iter()
        .find_map(|(key, value)| version_key_matches(key, version).then_some(value))
}

fn previous_recommendations(
    documentation: &Hash,
    previous_version: &str,
) -> Result<HashMap<String, String>, String> {
    let Some(entries) = version_entry(documentation, previous_version).and_then(Yaml::as_hash)
    else {
        return Err(format!(
            "pg-docs.yml has no documentation entry for {previous_version:?}"
        ));
    };
    let mut map = HashMap::new();
    for (name, doc) in entries {
        if let (Some(name), Some(text)) = (name.as_str(), doc["recomendations_conf"].as_str()) {
            map.insert(name.to_string(), text.to_string());
        }
    }
    Ok(map)
}

fn parse_front_matter(front_matter: &str, path: &Path) -> Result<HashMap<String, String>, String> {
    let mut fields = HashMap::new();
    for line in front_matter.lines() {
        let Some((key, value)) = line.split_once(": ") else {
            continue;
        };
        if let Ok(text) = serde_json::from_str::<String>(value) {
            fields.insert(key.to_string(), text);
        }
    }
    if fields.is_empty() {
        return Err(format!("{} has empty front matter", path.display()));
    }
    Ok(fields)
}

fn format_value(raw: Option<&str>, unit: Option<&str>) -> Result<String, String> {
    let Some(raw) = raw else {
        return Ok(String::new());
    };
    let Some(unit) = unit else {
        return Ok(raw.to_string());
    };
    let value: i64 = raw
        .parse()
        .map_err(|_| format!("cannot parse {raw:?} with unit {unit:?}"))?;
    if value <= 0 {
        return Ok(raw.to_string());
    }
    match unit {
        "kB" => Ok(format_kb(value)),
        "8kB" => Ok(format_kb(value * 8)),
        "MB" => {
            if value % 1024 == 0 {
                Ok(format!("{}GB", value / 1024))
            } else {
                Ok(format!("{value}MB"))
            }
        }
        other => Ok(format!("{value}{other}")),
    }
}

fn format_kb(kb: i64) -> String {
    const GB_IN_KB: i64 = 1024 * 1024;
    if kb % GB_IN_KB == 0 {
        format!("{}GB", kb / GB_IN_KB)
    } else if kb % 1024 == 0 {
        format!("{}MB", kb / 1024)
    } else {
        format!("{kb}kB")
    }
}

/// Turns the Markdown body of a parameter file into plain-text paragraphs.
fn markdown_paragraphs(body: &str) -> Vec<String> {
    let mut paragraphs = Vec::new();
    for block in body.trim().split("\n\n") {
        let lines: Vec<&str> = block
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        if lines.is_empty() {
            continue;
        }
        if lines.iter().all(|line| line.starts_with('>')) {
            let text_lines: Vec<String> = lines
                .iter()
                .map(|line| line.trim_start_matches('>').trim())
                .filter(|line| !line.starts_with("[!"))
                .map(plain_inline)
                .filter(|line| !line.is_empty())
                .collect();
            if !text_lines.is_empty() {
                paragraphs.push(text_lines.join(" "));
            }
        } else if lines.iter().all(|line| line.starts_with("- ")) {
            let items: Vec<String> = lines.iter().map(|line| plain_inline(line)).collect();
            paragraphs.push(items.join("\n"));
        } else {
            let joined = lines.join(" ");
            paragraphs.push(plain_inline(&joined));
        }
    }
    paragraphs
}

/// Strips inline Markdown links `[label](url)` and backticks `` `code` ``.
fn plain_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        if rest.starts_with('[')
            && let Some(close_bracket) = rest.find("](")
            && let Some(close_paren) = rest[close_bracket + 2..].find(')')
        {
            let label = &rest[1..close_bracket];
            out.push_str(&plain_inline(label));
            rest = &rest[close_bracket + 2 + close_paren + 1..];
            continue;
        }
        if let Some(after) = rest.strip_prefix('`') {
            rest = after;
            continue;
        }
        let next = rest.chars().next().expect("non-empty");
        out.push(next);
        rest = &rest[next.len_utf8()..];
    }
    out
}

fn quote(value: &str) -> String {
    serde_json::to_string(value).expect("a string is JSON")
}
