//! The `"19"` key in `pg-docs.yml` is generated from `parameters/19` and
//! stays in sync with the generator.

use std::fs;
use std::path::{Path, PathBuf};

use pgconfig_parameter_docs::pg_docs::{TUNED_PARAMETERS_19, render_version, write_version};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load_committed_pg_docs() -> (String, String) {
    let pg_docs_yml = fs::read_to_string(repo_root().join("pg-docs.yml"))
        .expect("read pg-docs.yml")
        .replace("\r\n", "\n");
    let marker = "\n  \"19\":\n";
    let start = pg_docs_yml
        .find(marker)
        .expect("pg-docs.yml contains the \"19\" key")
        + 1;
    (
        pg_docs_yml[..start].to_string(),
        pg_docs_yml[start..].to_string(),
    )
}

fn temp_pg_docs_path(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "pgconfig-pg-docs-{label}-{}.yml",
        std::process::id()
    ))
}

#[test]
fn pg_docs_key_19_matches_the_generator_output() {
    let (prefix, committed) = load_committed_pg_docs();
    let generated = render_version(
        &repo_root().join("parameters"),
        &prefix,
        "19",
        "18",
        TUNED_PARAMETERS_19,
    )
    .expect("generate \"19\" key");

    assert_eq!(committed, generated);
}

#[test]
fn write_version_is_append_only_and_preserves_later_keys() {
    let parameters_dir = repo_root().join("parameters");
    let (prefix, committed_19) = load_committed_pg_docs();

    let temp_path = temp_pg_docs_path("append-only");
    let _cleanup = RemoveFile(temp_path.clone());

    fs::write(&temp_path, &prefix).expect("write seed pg-docs");
    write_version(&parameters_dir, &temp_path, "19", "18", TUNED_PARAMETERS_19)
        .expect("insert missing 19 key");
    let after_insert = fs::read_to_string(&temp_path).expect("read after insert");
    assert_eq!(after_insert, format!("{prefix}{committed_19}"));

    let key_20 = "  \"20\":\n    shared_buffers:\n      title: shared_buffers\n";
    let with_20 = format!("{after_insert}{key_20}");
    fs::write(&temp_path, &with_20).expect("append synthetic 20 key");

    write_version(&parameters_dir, &temp_path, "19", "18", TUNED_PARAMETERS_19)
        .expect("identical rerun is a no-op");
    assert_eq!(
        fs::read_to_string(&temp_path).expect("read after rerun"),
        with_20
    );

    let altered_19 = committed_19.replacen("io_max_workers", "io_max_workers_modified", 1);
    let mutated = format!("{prefix}{altered_19}{key_20}");
    fs::write(&temp_path, &mutated).expect("write mutated 19 key");

    let err = write_version(&parameters_dir, &temp_path, "19", "18", TUNED_PARAMETERS_19)
        .expect_err("refuse to overwrite a differing existing key");
    assert!(err.contains("\"19\""), "{err}");
    assert_eq!(
        fs::read_to_string(&temp_path).expect("read after refusal"),
        mutated
    );
}

#[test]
fn write_version_detects_existing_key_in_crlf_file() {
    let parameters_dir = repo_root().join("parameters");
    let (prefix, committed_19) = load_committed_pg_docs();
    let crlf_prefix = prefix.replace('\n', "\r\n");
    let crlf_19 = committed_19.replace('\n', "\r\n");
    let crlf_full = format!("{crlf_prefix}{crlf_19}");

    let temp_path = temp_pg_docs_path("crlf");
    let _cleanup = RemoveFile(temp_path.clone());

    fs::write(&temp_path, &crlf_prefix).expect("write CRLF seed");
    write_version(&parameters_dir, &temp_path, "19", "18", TUNED_PARAMETERS_19)
        .expect("append to CRLF file without altering existing bytes");
    let after_insert = fs::read_to_string(&temp_path).expect("read after CRLF insert");
    assert_eq!(after_insert, format!("{crlf_prefix}{committed_19}"));

    fs::write(&temp_path, &crlf_full).expect("write CRLF file with 19 key");
    write_version(&parameters_dir, &temp_path, "19", "18", TUNED_PARAMETERS_19)
        .expect("identical CRLF key is a no-op");
    assert_eq!(
        fs::read_to_string(&temp_path).expect("read after CRLF rerun"),
        crlf_full
    );

    let altered_crlf_19 = crlf_19.replacen("io_max_workers", "io_max_workers_modified", 1);
    let mutated_crlf = format!("{crlf_prefix}{altered_crlf_19}");
    fs::write(&temp_path, &mutated_crlf).expect("write mutated CRLF file");

    let err = write_version(&parameters_dir, &temp_path, "19", "18", TUNED_PARAMETERS_19)
        .expect_err("refuse to append duplicate key to differing CRLF file");
    assert!(err.contains("\"19\""), "{err}");
    assert_eq!(
        fs::read_to_string(&temp_path).expect("read after CRLF refusal"),
        mutated_crlf
    );
}

#[test]
fn write_version_detects_single_quoted_existing_key() {
    let parameters_dir = repo_root().join("parameters");
    let (prefix, committed_19) = load_committed_pg_docs();
    let single_quoted_19 = committed_19
        .strip_prefix("  \"19\":\n")
        .map(|rest| format!("  '19':\n{rest}"))
        .expect("committed 19 header");
    let single_quoted_full = format!("{prefix}{single_quoted_19}");

    let temp_path = temp_pg_docs_path("single-quoted");
    let _cleanup = RemoveFile(temp_path.clone());

    fs::write(&temp_path, &single_quoted_full).expect("write single-quoted 19 key");
    write_version(&parameters_dir, &temp_path, "19", "18", TUNED_PARAMETERS_19)
        .expect("identical single-quoted key is a no-op");
    assert_eq!(
        fs::read_to_string(&temp_path).expect("read after single-quoted rerun"),
        single_quoted_full
    );

    let key_20 = "  \"20\":\n    shared_buffers:\n      title: shared_buffers\n";
    let altered_single_quoted =
        single_quoted_19.replacen("io_max_workers", "io_max_workers_modified", 1);
    let mutated = format!("{prefix}{altered_single_quoted}{key_20}");
    fs::write(&temp_path, &mutated).expect("write mutated single-quoted 19 key");

    let err = write_version(&parameters_dir, &temp_path, "19", "18", TUNED_PARAMETERS_19)
        .expect_err("refuse to append duplicate key for differing single-quoted key");
    assert!(err.contains("\"19\""), "{err}");
    assert_eq!(
        fs::read_to_string(&temp_path).expect("read after single-quoted refusal"),
        mutated
    );
}

struct RemoveFile(PathBuf);

impl Drop for RemoveFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
