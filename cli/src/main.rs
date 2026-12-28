//! `cloud-plugin` scaffolds Spitzli Cloud plugins from this repository's own
//! example and pins their Protobuf descriptor in `manifest.yml`.

use std::{
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

use sha2::{Digest, Sha256};

/// The plugin in this repository is the scaffold source. `new` renames these values.
const NAMESPACE: &str = "example.projectnotice.v1";
const SLUG: &str = "project_notice";
const TITLE: &str = "Project notice";

/// Every file of a plugin, embedded so `new` works from any checkout or `cargo install`.
const FILES: &[(&str, &str)] = &[
    (
        ".github/workflows/ci.yml",
        include_str!("../../.github/workflows/ci.yml"),
    ),
    (
        ".github/workflows/release.yml",
        include_str!("../../.github/workflows/release.yml"),
    ),
    (
        ".github/versions.py",
        include_str!("../../.github/versions.py"),
    ),
    (
        ".github/release.mjs",
        include_str!("../../.github/release.mjs"),
    ),
    (".gitignore", include_str!("../../.gitignore")),
    ("Cargo.lock", include_str!("../../Cargo.lock")),
    ("Cargo.toml", include_str!("../../Cargo.toml")),
    ("LICENSE", include_str!("../../LICENSE")),
    ("NOTICE", include_str!("../../NOTICE")),
    ("README.md", include_str!("../../README.md")),
    ("manifest.yml", include_str!("../../manifest.yml")),
    (
        "rust-toolchain.toml",
        include_str!("../../rust-toolchain.toml"),
    ),
    ("cli/Cargo.toml", include_str!("../Cargo.toml")),
    ("cli/src/main.rs", include_str!("main.rs")),
    (
        "provider/Cargo.toml",
        include_str!("../../provider/Cargo.toml"),
    ),
    ("provider/build.rs", include_str!("../../provider/build.rs")),
    (
        "provider/src/main.rs",
        include_str!("../../provider/src/main.rs"),
    ),
    ("buf.yaml", include_str!("../../buf.yaml")),
    ("buf.lock", include_str!("../../buf.lock")),
    (
        "proto/example/projectnotice/v1/project_notice.proto",
        include_str!("../../proto/example/projectnotice/v1/project_notice.proto"),
    ),
];

const USAGE: &str = "\
Usage:
  cloud-plugin new DESTINATION --name NAME --namespace PACKAGE.vN [--version X.Y.Z]
  cloud-plugin descriptor [--check] [--dir PLUGIN_DIR]

new         Create an independently buildable plugin in an empty or new directory.
            NAME is the display title (letters, digits, spaces, hyphens; up to 80).
            PACKAGE.vN is the Protobuf package, for example acme.invoices.v1.
descriptor  Regenerate descriptor.bin from the plugin's .proto and pin its SHA-256
            in manifest.yml. --check fails instead of writing when either is stale.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("cloud-plugin: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let (command, rest) = args.split_first().ok_or(USAGE)?;
    let mut positional = Vec::new();
    let (mut name, mut namespace, mut version, mut dir) = (None, None, None, None);
    let mut check = false;
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().cloned().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--name" => name = Some(value()?),
            "--namespace" => namespace = Some(value()?),
            "--version" => version = Some(value()?),
            "--dir" => dir = Some(value()?),
            "--check" => check = true,
            flag if flag.starts_with('-') => {
                return Err(format!("unknown option {flag}\n\n{USAGE}"));
            }
            _ => positional.push(arg.clone()),
        }
    }
    match (command.as_str(), positional.as_slice()) {
        ("new", [destination]) => {
            let plugin = Plugin::new(
                &name.ok_or("--name is required")?,
                &namespace.ok_or("--namespace is required")?,
                version.as_deref().unwrap_or("0.1.0"),
            )?;
            let destination = PathBuf::from(destination);
            plugin.write(&destination)?;
            let sha = descriptor(&destination, false)?;
            println!(
                "Created {} ({}) in {}\nDescriptor SHA-256: {sha}\n\nNext:\n  cd {}\n  cargo test --locked\n  cargo build --locked",
                plugin.title,
                plugin.namespace,
                destination.display(),
                destination.display()
            );
            Ok(())
        }
        ("descriptor", []) => {
            let dir = PathBuf::from(dir.as_deref().unwrap_or("."));
            let sha = descriptor(&dir, check)?;
            println!("descriptor.bin {sha}");
            Ok(())
        }
        ("help" | "--help" | "-h", _) => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

struct Plugin {
    title: String,
    namespace: String,
    slug: String,
    version: String,
}

impl Plugin {
    fn new(name: &str, namespace: &str, version: &str) -> Result<Self, String> {
        validate_namespace(namespace)?;
        let title = name.trim();
        if !(1..=80).contains(&title.len())
            || !title.starts_with(|c: char| c.is_ascii_alphabetic())
            || !title
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-')
        {
            return Err(
                "--name must start with a letter and use up to 80 letters, digits, spaces or hyphens"
                    .into(),
            );
        }
        let mut slug = String::new();
        for c in title.chars() {
            if c.is_ascii_alphanumeric() {
                slug.push(c.to_ascii_lowercase());
            } else if !slug.ends_with('_') {
                slug.push('_');
            }
        }
        let slug = slug.trim_end_matches('_').to_owned();
        if !identifier(&slug) {
            return Err("--name must produce an identifier of at most 64 characters".into());
        }
        let semver = version.split('.').collect::<Vec<_>>();
        if semver.len() != 3
            || !semver.iter().all(|part| {
                !part.is_empty()
                    && part.len() <= 9
                    && part.bytes().all(|b| b.is_ascii_digit())
                    && (part.len() == 1 || !part.starts_with('0'))
            })
        {
            return Err("--version must be MAJOR.MINOR.PATCH, for example 0.1.0".into());
        }
        Ok(Self {
            title: title.into(),
            namespace: namespace.into(),
            slug,
            version: version.into(),
        })
    }

    fn render(&self, text: &str) -> String {
        let tokens = [
            (NAMESPACE.to_owned(), self.namespace.clone()),
            (
                NAMESPACE.replace('.', "/"),
                self.namespace.replace('.', "/"),
            ),
            (
                NAMESPACE.replace('.', "_"),
                self.namespace.replace('.', "_"),
            ),
            (TITLE.to_owned(), self.title.clone()),
            (SLUG.to_owned(), self.slug.clone()),
            (SLUG.replace('_', "-"), self.slug.replace('_', "-")),
        ];
        replace_once(text, &tokens)
    }

    /// Writes every file with `create_new`, so existing files are never replaced.
    fn write(&self, destination: &Path) -> Result<(), String> {
        match fs::read_dir(destination) {
            Ok(entries) => {
                if entries.count() != 0 {
                    return Err(format!(
                        "{} is not empty; choose a new or empty directory",
                        destination.display()
                    ));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{}: {error}", destination.display())),
        }
        for (path, contents) in FILES {
            let mut contents = self.render(contents);
            let path = if path.ends_with(".proto") && !path.starts_with("proto/spitzli/cloud/") {
                format!(
                    "proto/{}/{}.proto",
                    self.namespace.replace('.', "/"),
                    self.slug
                )
            } else {
                self.render(path)
            };
            if path == "Cargo.toml" {
                contents = contents.replacen(
                    &format!("version = \"{}\"", env!("CARGO_PKG_VERSION")),
                    &format!("version = \"{}\"", self.version),
                    1,
                );
            } else if path == "Cargo.lock" {
                for name in [
                    "cloud-plugin".to_owned(),
                    self.render("project-notice-provider"),
                ] {
                    let prefix = format!("name = \"{name}\"\nversion = ");
                    contents = contents.replace(
                        &format!("{prefix}\"{}\"", env!("CARGO_PKG_VERSION")),
                        &format!("{prefix}\"{}\"", self.version),
                    );
                }
            }
            if path == "manifest.yml" {
                contents = contents
                    .lines()
                    .map(|line| {
                        if line.starts_with("version:") {
                            format!("version: {}", self.version)
                        } else {
                            line.to_owned()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
                    + "\n";
            }
            let target = destination.join(&path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("{}: {error}", parent.display()))?;
            }
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)
                .and_then(|mut file| file.write_all(contents.as_bytes()))
                .map_err(|error| format!("{}: {error}", target.display()))?;
        }
        Ok(())
    }
}

/// Replaces template tokens in one pass, so replacement text is never rewritten again.
fn replace_once(text: &str, tokens: &[(String, String)]) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    'scan: while let Some(c) = rest.chars().next() {
        for (from, to) in tokens {
            if let Some(after) = rest.strip_prefix(from.as_str()) {
                output.push_str(to);
                rest = after;
                continue 'scan;
            }
        }
        output.push(c);
        rest = &rest[c.len_utf8()..];
    }
    output
}

/// The same namespace rules Spitzli Cloud applies in `server validate-extension`.
fn validate_namespace(namespace: &str) -> Result<(), String> {
    let (package, version) = namespace.rsplit_once('.').unwrap_or_default();
    let reserved = ["spitzli.cloud", "spitzli.provider"]
        .iter()
        .any(|reserved| package == *reserved || package.starts_with(&format!("{reserved}.")));
    let versioned = version.strip_prefix('v').is_some_and(|digits| {
        digits.starts_with(|c: char| ('1'..='9').contains(&c))
            && digits.len() <= 9
            && digits.bytes().all(|b| b.is_ascii_digit())
    });
    if namespace.len() > 100
        || package.is_empty()
        || !package.split('.').all(identifier)
        || reserved
        || !versioned
    {
        return Err(
            "--namespace must be a versioned Protobuf package outside spitzli.cloud and spitzli.provider, for example acme.invoices.v1"
                .into(),
        );
    }
    Ok(())
}

fn identifier(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value.as_bytes()[0].is_ascii_lowercase()
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Builds `descriptor.bin` (the plugin file only, without imports) and pins its SHA-256.
fn descriptor(dir: &Path, check: bool) -> Result<String, String> {
    let manifest_path = dir.join("manifest.yml");
    let manifest = fs::read_to_string(&manifest_path)
        .map_err(|error| format!("{}: {error}", manifest_path.display()))?;
    let namespace = manifest
        .lines()
        .find_map(|line| line.strip_prefix("namespace:"))
        .map(str::trim)
        .ok_or("manifest.yml has no namespace")?;
    validate_namespace(namespace)?;
    let source = dir.join("proto").join(namespace.replace('.', "/"));
    let mut protos = fs::read_dir(&source)
        .map_err(|error| format!("{}: {error}", source.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "proto")
        })
        .collect::<Vec<_>>();
    let proto = match protos.len() {
        1 => protos.remove(0),
        _ => return Err(format!("expected one .proto file in {}", source.display())),
    };
    let output = std::env::temp_dir().join(format!("cloud-plugin-{}.bin", std::process::id()));
    let relative = proto.strip_prefix(dir).map_err(|error| error.to_string())?;
    let buf = std::env::var_os("BUF").unwrap_or_else(|| "buf".into());
    let status = Command::new(buf)
        .current_dir(dir)
        .args([
            "build",
            "--as-file-descriptor-set",
            "--exclude-imports",
            "--exclude-source-info",
        ])
        .arg("--path")
        .arg(relative)
        .arg("-o")
        .arg(&output)
        .status()
        .map_err(|error| format!("Buf CLI required to generate the descriptor: {error}"))?;
    let bytes = fs::read(&output).map_err(|error| format!("Buf output: {error}"));
    let _ = fs::remove_file(&output);
    if !status.success() {
        return Err(format!("buf build failed for {}", proto.display()));
    }
    let bytes = bytes?;
    let sha = format!("{:x}", Sha256::digest(&bytes));
    let pinned = manifest
        .lines()
        .map(|line| {
            if line.starts_with("descriptor_sha256:") {
                format!("descriptor_sha256: {sha}")
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let descriptor_path = dir.join("descriptor.bin");
    if check {
        if fs::read(&descriptor_path).ok().as_deref() != Some(bytes.as_slice())
            || pinned != manifest
        {
            return Err(
                "descriptor.bin or manifest.yml is stale; run `cargo run -p cloud-plugin -- descriptor`"
                    .into(),
            );
        }
    } else {
        fs::write(&descriptor_path, &bytes)
            .map_err(|error| format!("{}: {error}", descriptor_path.display()))?;
        fs::write(&manifest_path, pinned)
            .map_err(|error| format!("{}: {error}", manifest_path.display()))?;
    }
    Ok(sha)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("cloud-plugin-test-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn validates_inputs_like_spitzli_cloud() {
        for valid in ["acme.invoices.v1", "a.v2", "acme.team_tools.v10"] {
            assert!(validate_namespace(valid).is_ok(), "{valid}");
        }
        for invalid in [
            "",
            "v1",
            "acme",
            "acme.v0",
            "acme.V1",
            "Acme.tools.v1",
            "acme..v1",
            "acme.tools.v01",
            "spitzli.cloud.v1",
            "spitzli.cloud.extra.v1",
            "spitzli.provider.v1",
            "acme.1tools.v1",
        ] {
            assert!(validate_namespace(invalid).is_err(), "{invalid}");
        }
        assert_eq!(
            Plugin::new("Invoice Status 2", "acme.invoices.v1", "1.2.3")
                .unwrap()
                .slug,
            "invoice_status_2"
        );
        assert_eq!(
            Plugin::new("  Team - tools ", "acme.invoices.v1", "0.1.0")
                .unwrap()
                .slug,
            "team_tools"
        );
        for name in ["", "1st", "Notes: v2", "a#b", "Ünicode", &"x".repeat(81)] {
            assert!(
                Plugin::new(name, "acme.invoices.v1", "0.1.0").is_err(),
                "{name}"
            );
        }
        for version in ["1", "1.0", "01.0.0", "1.0.0-beta", "v1.0.0"] {
            assert!(
                Plugin::new("Notes", "acme.invoices.v1", version).is_err(),
                "{version}"
            );
        }
    }

    #[test]
    fn replaces_tokens_once() {
        let plugin =
            Plugin::new("Project notice extra", "acme.project_notice.v1", "0.1.0").unwrap();
        assert_eq!(
            plugin.render(&format!("{NAMESPACE} {TITLE} {SLUG}")),
            "acme.project_notice.v1 Project notice extra project_notice_extra"
        );
    }

    #[test]
    fn scaffolds_an_independent_plugin_and_protects_existing_files() {
        let dir = scratch("new");
        let plugin = Plugin::new("Scaffold test", "zz.scaffoldtest.v1", "2.0.0").unwrap();
        plugin.write(&dir).unwrap();
        let sha = descriptor(&dir, false).unwrap();
        assert_eq!(descriptor(&dir, true).unwrap(), sha);
        let manifest = fs::read_to_string(dir.join("manifest.yml")).unwrap();
        for line in [
            "namespace: zz.scaffoldtest.v1",
            "version: 2.0.0",
            "rpc: /zz.scaffoldtest.v1.Plugin/Read",
            "permission: zz.scaffoldtest.v1.scaffold_test.read",
            "rest: /v1/projects/{project_id}/extensions/zz.scaffoldtest.v1/scaffold_test",
            "mcp: zz_scaffoldtest_v1_scaffold_test",
            "    title: Scaffold test",
        ] {
            assert!(
                manifest.lines().any(|candidate| candidate == line),
                "{line}"
            );
        }
        assert!(manifest.contains(&format!("descriptor_sha256: {sha}")));
        assert!(
            dir.join("proto/zz/scaffoldtest/v1/scaffold_test.proto")
                .is_file()
        );
        let lock = fs::read_to_string(dir.join("Cargo.lock")).unwrap();
        assert!(lock.contains("name = \"scaffold-test-provider\""));
        assert!(lock.contains("name = \"scaffold-test-provider\"\nversion = \"2.0.0\""));
        assert!(lock.contains("name = \"cloud-plugin\"\nversion = \"2.0.0\""));
        assert!(dir.join(".github/workflows/release.yml").is_file());
        assert!(dir.join(".github/release.mjs").is_file());
        let leftovers = [
            NAMESPACE.to_owned(),
            NAMESPACE.replace('.', "/"),
            SLUG.replace('_', "-"),
        ];
        for (path, _) in FILES.iter().filter(|(path, _)| !path.ends_with(".proto")) {
            let text = fs::read_to_string(dir.join(plugin.render(path))).unwrap();
            assert!(
                !leftovers.iter().any(|token| text.contains(token.as_str())),
                "{path}"
            );
        }
        fs::write(dir.join("descriptor.bin"), b"tampered").unwrap();
        assert!(descriptor(&dir, true).is_err());
        assert!(plugin.write(&dir).unwrap_err().contains("not empty"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
