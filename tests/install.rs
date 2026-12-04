//! PUB-7. The installer, run against stand ins for curl and uname
//! so no test reaches the network. The curl stand in serves each
//! release file from a local directory by the last segment of the
//! URL it is asked for and records every URL in a log, and the
//! uname stand in answers the system and machine the test names.
#![cfg(unix)]

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{root, temp_dir};
use sha2::{Digest, Sha256};

const REPO_URL: &str = "https://github.com/david-engelmann/westering";

const CURL: &str = "#!/bin/sh
out=''
url=''
while [ \"$#\" -gt 0 ]; do
  case \"$1\" in
    -o) out=\"$2\"; shift 2 ;;
    https://*) url=\"$1\"; shift ;;
    *) shift ;;
  esac
done
printf '%s\\n' \"$url\" >> \"$FAKE_LOG\"
name=\"${url##*/}\"
if [ -f \"$FAKE_RELEASE/$name\" ]; then
  cp \"$FAKE_RELEASE/$name\" \"$out\"
else
  exit 22
fi
";

const UNAME: &str = "#!/bin/sh
case \"$1\" in
  -s) printf '%s\\n' \"$FAKE_OS\" ;;
  -m) printf '%s\\n' \"$FAKE_ARCH\" ;;
esac
";

/// A binary that answers --help with status 0.
const RUNS: &str = "#!/bin/sh\necho stand in westering\n";

/// A binary that cannot run, standing in for one built for
/// another machine.
const FAILS: &str = "#!/bin/sh\nexit 1\n";

struct Sandbox {
    dir: PathBuf,
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
    fetched: Vec<String>,
}

fn write_executable(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

impl Sandbox {
    fn new(tag: &str) -> Sandbox {
        let dir = temp_dir(tag);
        for sub in ["bin", "release", "home", "stage"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        write_executable(&dir.join("bin/curl"), CURL);
        write_executable(&dir.join("bin/uname"), UNAME);
        Sandbox { dir }
    }

    fn release(&self) -> PathBuf {
        self.dir.join("release")
    }

    fn home(&self) -> PathBuf {
        self.dir.join("home")
    }

    /// Publish an archive for the tag and target that holds the
    /// binary text, laid out the way the release workflow lays it
    /// out, and return the archive's name.
    fn publish(&self, tag: &str, target: &str, binary: &str) -> String {
        let stem = format!("westering-{tag}-{target}");
        let folder = self.dir.join("stage").join(&stem);
        std::fs::create_dir_all(&folder).unwrap();
        write_executable(&folder.join("westering"), binary);
        let archive = format!("{stem}.tar.gz");
        let status = Command::new("tar")
            .arg("-C")
            .arg(self.dir.join("stage"))
            .arg("-czf")
            .arg(self.release().join(&archive))
            .arg(&stem)
            .status()
            .expect("tar runs");
        assert!(status.success());
        archive
    }

    /// Write SHA256SUMS with the true digest of each named archive.
    fn sums_for(&self, archives: &[&str]) {
        let mut text = String::new();
        for name in archives {
            let bytes = std::fs::read(self.release().join(name)).unwrap();
            text.push_str(&format!("{}  {}\n", sha256_hex(&bytes), name));
        }
        std::fs::write(self.release().join("SHA256SUMS"), text).unwrap();
    }

    fn run(&self, os: &str, arch: &str, args: &[&str], extra_env: &[(&str, &str)]) -> Run {
        let log = self.dir.join("fetched.log");
        std::fs::write(&log, "").unwrap();
        let path = format!(
            "{}:/usr/bin:/bin:/usr/sbin:/sbin",
            self.dir.join("bin").display()
        );
        let mut command = Command::new("sh");
        command
            .arg(root().join("install.sh"))
            .args(args)
            .current_dir(&self.dir)
            .env_clear()
            .env("PATH", &path)
            .env("HOME", self.home())
            .env("TMPDIR", &self.dir)
            .env("FAKE_LOG", &log)
            .env("FAKE_RELEASE", self.release())
            .env("FAKE_OS", os)
            .env("FAKE_ARCH", arch);
        for (name, value) in extra_env {
            command.env(name, value);
        }
        let output = command.output().expect("installer runs");
        Run {
            code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8(output.stdout).unwrap(),
            stderr: String::from_utf8(output.stderr).unwrap(),
            fetched: std::fs::read_to_string(&log)
                .unwrap()
                .lines()
                .map(str::to_string)
                .collect(),
        }
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn download(tag: &str, name: &str) -> String {
    format!("{REPO_URL}/releases/download/{tag}/{name}")
}

#[test]
fn each_system_and_machine_installs_its_own_archive() {
    // PUB-7a and PUB-7d. Each supported pair selects its target,
    // fetches that archive and SHA256SUMS from the tagged release,
    // and installs the binary with mode 0755 under --to.
    let cases = [
        ("Linux", "x86_64", "x86_64-unknown-linux-musl"),
        ("Linux", "amd64", "x86_64-unknown-linux-musl"),
        ("Linux", "aarch64", "aarch64-unknown-linux-musl"),
        ("Linux", "arm64", "aarch64-unknown-linux-musl"),
        ("Darwin", "x86_64", "x86_64-apple-darwin"),
        ("Darwin", "arm64", "aarch64-apple-darwin"),
        ("Darwin", "aarch64", "aarch64-apple-darwin"),
    ];
    for (os, arch, target) in cases {
        let sandbox = Sandbox::new("install-each");
        // A decoy archive for another target stands in the same
        // release, so a wrong selection installs the wrong binary.
        let decoy_target = if target.contains("linux") {
            "aarch64-apple-darwin"
        } else {
            "x86_64-unknown-linux-musl"
        };
        let archive = sandbox.publish("v0.1.0", target, RUNS);
        let decoy = sandbox.publish("v0.1.0", decoy_target, "#!/bin/sh\necho decoy\n");
        sandbox.sums_for(&[&archive, &decoy]);
        let to = sandbox.dir.join("dest");
        let to_text = to.display().to_string();
        let run = sandbox.run(os, arch, &["--version", "0.1.0", "--to", &to_text], &[]);
        assert_eq!(run.code, 0, "{os} {arch} stderr {}", run.stderr);
        assert_eq!(
            run.fetched,
            vec![
                download("v0.1.0", &archive),
                download("v0.1.0", "SHA256SUMS")
            ],
            "{os} {arch}"
        );
        let installed = to.join("westering");
        assert_eq!(std::fs::read_to_string(&installed).unwrap(), RUNS);
        let mode = std::fs::metadata(&installed).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755, "{os} {arch}");
        assert_eq!(
            run.stdout,
            format!(
                "installed westering (v0.1.0) to {to_text}/westering\n\
                 note {to_text} is not on PATH, add it to run westering by name\n"
            )
        );
        assert_eq!(run.stderr, "");
    }
}

#[test]
fn an_unsupported_system_or_machine_exits_1_before_any_fetch() {
    // PUB-7a. A pair outside the supported four exits 1 with one
    // line naming it, and nothing is fetched.
    let cases = [
        (
            "Linux",
            "armv7l",
            "error unsupported Linux architecture armv7l\n",
        ),
        (
            "Darwin",
            "ppc",
            "error unsupported macOS architecture ppc\n",
        ),
        (
            "FreeBSD",
            "amd64",
            "error unsupported operating system FreeBSD\n",
        ),
    ];
    for (os, arch, line) in cases {
        let sandbox = Sandbox::new("install-unsupported");
        let to = sandbox.dir.join("dest").display().to_string();
        let run = sandbox.run(os, arch, &["--version", "v0.1.0", "--to", &to], &[]);
        assert_eq!(run.code, 1, "{os} {arch}");
        assert_eq!(run.stderr, line);
        assert!(run.fetched.is_empty(), "{:?}", run.fetched);
        assert!(!sandbox.dir.join("dest").exists());
    }
}

/// The value of a key in the TOML table with the given header.
fn toml_value(text: &str, header: &str, key: &str) -> String {
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == header;
            continue;
        }
        if inside
            && let Some((name, value)) = line.split_once('=')
            && name.trim() == key
        {
            return value.trim().trim_matches('"').to_string();
        }
    }
    panic!("{header} carries no {key}");
}

fn render(template: &str, version: &str, target: &str) -> String {
    template
        .replace("{ repo }", REPO_URL)
        .replace("{ version }", version)
        .replace("{ target }", target)
        .replace("{ bin }", "westering")
        .replace("{ binary-ext }", "")
}

#[test]
fn binstall_and_the_release_workflow_name_the_archive_the_installer_fetches() {
    // PUB-7a. The binstall template in Cargo.toml, rendered for a
    // version and target, is the URL the installer fetched for that
    // target, and its binary path is the path inside the archive.
    // The Linux overrides point the gnu targets at the musl archive.
    let cargo = std::fs::read_to_string(root().join("Cargo.toml")).unwrap();
    assert_eq!(toml_value(&cargo, "[package]", "repository"), REPO_URL);
    let cases = [
        (
            "Darwin",
            "arm64",
            "aarch64-apple-darwin",
            "[package.metadata.binstall]",
        ),
        (
            "Darwin",
            "x86_64",
            "x86_64-apple-darwin",
            "[package.metadata.binstall]",
        ),
        (
            "Linux",
            "x86_64",
            "x86_64-unknown-linux-musl",
            "[package.metadata.binstall.overrides.x86_64-unknown-linux-gnu]",
        ),
        (
            "Linux",
            "aarch64",
            "aarch64-unknown-linux-musl",
            "[package.metadata.binstall.overrides.aarch64-unknown-linux-gnu]",
        ),
    ];
    for (os, arch, target, table) in cases {
        let sandbox = Sandbox::new("install-binstall");
        let archive = sandbox.publish("v0.1.0", target, RUNS);
        sandbox.sums_for(&[&archive]);
        let to = sandbox.dir.join("dest").display().to_string();
        let run = sandbox.run(os, arch, &["--version", "v0.1.0", "--to", &to], &[]);
        assert_eq!(run.code, 0, "{}", run.stderr);
        let pkg_url = render(&toml_value(&cargo, table, "pkg-url"), "0.1.0", target);
        assert_eq!(run.fetched[0], pkg_url, "{table}");
        let bin_dir = render(&toml_value(&cargo, table, "bin-dir"), "0.1.0", target);
        assert_eq!(bin_dir, format!("westering-v0.1.0-{target}/westering"));
    }
    let workflow = std::fs::read_to_string(root().join(".github/workflows/release.yml")).unwrap();
    for line in [
        "STEM=\"westering-${TAG}-${MATRIX_TARGET}\"",
        "cp \"target/${MATRIX_TARGET}/release/westering\" \"dist/${STEM}/westering\"",
        "tar -C dist -czf \"dist/${STEM}.tar.gz\" \"${STEM}\"",
    ] {
        assert!(workflow.contains(line), "release.yml lost {line}");
    }
}

#[test]
fn a_checksum_mismatch_exits_3_and_installs_nothing() {
    // PUB-7b.
    let sandbox = Sandbox::new("install-mismatch");
    let archive = sandbox.publish("v0.1.0", "x86_64-apple-darwin", RUNS);
    std::fs::write(
        sandbox.release().join("SHA256SUMS"),
        format!("{}  {}\n", "0".repeat(64), archive),
    )
    .unwrap();
    let to = sandbox.dir.join("dest").display().to_string();
    let run = sandbox.run(
        "Darwin",
        "x86_64",
        &["--version", "v0.1.0", "--to", &to],
        &[],
    );
    assert_eq!(run.code, 3);
    assert_eq!(
        run.stderr,
        format!("error SHA-256 mismatch for {archive}\n")
    );
    assert!(!sandbox.dir.join("dest").exists());
}

#[test]
fn an_archive_missing_from_sha256sums_exits_3_and_installs_nothing() {
    // PUB-7b. SHA256SUMS lists only another target's archive.
    let sandbox = Sandbox::new("install-unlisted");
    let archive = sandbox.publish("v0.1.0", "x86_64-apple-darwin", RUNS);
    let other = sandbox.publish("v0.1.0", "aarch64-apple-darwin", RUNS);
    sandbox.sums_for(&[&other]);
    let to = sandbox.dir.join("dest").display().to_string();
    let run = sandbox.run(
        "Darwin",
        "x86_64",
        &["--version", "v0.1.0", "--to", &to],
        &[],
    );
    assert_eq!(run.code, 3);
    assert_eq!(
        run.stderr,
        format!("error {archive} not listed in SHA256SUMS\n")
    );
    assert!(!sandbox.dir.join("dest").exists());
}

#[test]
fn a_binary_that_does_not_run_exits_1_and_installs_nothing() {
    // PUB-7c.
    let sandbox = Sandbox::new("install-probe");
    let archive = sandbox.publish("v0.1.0", "x86_64-apple-darwin", FAILS);
    sandbox.sums_for(&[&archive]);
    let to = sandbox.dir.join("dest").display().to_string();
    let run = sandbox.run(
        "Darwin",
        "x86_64",
        &["--version", "v0.1.0", "--to", &to],
        &[],
    );
    assert_eq!(run.code, 1);
    assert_eq!(
        run.stderr,
        "error the downloaded binary did not run on this machine\n"
    );
    assert!(!sandbox.dir.join("dest").exists());
}

#[test]
fn the_destination_falls_back_to_the_variable_then_home() {
    // PUB-7d. With no --to the variable names the directory, and
    // with neither the binary lands in $HOME/.local/bin. A directory
    // already on PATH draws no note.
    let sandbox = Sandbox::new("install-destination");
    let archive = sandbox.publish("v0.1.0", "aarch64-apple-darwin", RUNS);
    sandbox.sums_for(&[&archive]);

    let chosen = sandbox.dir.join("chosen");
    let chosen_text = chosen.display().to_string();
    let run = sandbox.run(
        "Darwin",
        "arm64",
        &["--version", "v0.1.0"],
        &[("WESTERING_INSTALL_DIR", &chosen_text)],
    );
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(chosen.join("westering").exists());
    assert!(!sandbox.home().join(".local/bin/westering").exists());

    let run = sandbox.run("Darwin", "arm64", &["--version", "v0.1.0"], &[]);
    assert_eq!(run.code, 0, "{}", run.stderr);
    let home_bin = sandbox.home().join(".local/bin");
    assert!(home_bin.join("westering").exists());
    assert!(run.stdout.contains("is not on PATH"));

    // The same install with the destination on PATH prints only
    // the installed line.
    let on_path = sandbox.dir.join("bin").display().to_string();
    let run = sandbox.run(
        "Darwin",
        "arm64",
        &["--version", "v0.1.0", "--to", &on_path],
        &[],
    );
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(
        run.stdout,
        format!("installed westering (v0.1.0) to {on_path}/westering\n")
    );
}

#[test]
fn no_version_reads_the_tag_from_the_latest_release_record() {
    // PUB-7a.
    let sandbox = Sandbox::new("install-latest");
    std::fs::write(
        sandbox.release().join("latest"),
        "{\n  \"url\": \"x\",\n  \"tag_name\": \"v0.2.0\",\n  \"name\": \"v0.2.0\"\n}\n",
    )
    .unwrap();
    let archive = sandbox.publish("v0.2.0", "x86_64-unknown-linux-musl", RUNS);
    sandbox.sums_for(&[&archive]);
    let to = sandbox.dir.join("dest").display().to_string();
    let run = sandbox.run("Linux", "x86_64", &["--to", &to], &[]);
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(
        run.fetched,
        vec![
            "https://api.github.com/repos/david-engelmann/westering/releases/latest".to_string(),
            download("v0.2.0", &archive),
            download("v0.2.0", "SHA256SUMS"),
        ]
    );
    assert!(run.stdout.starts_with("installed westering (v0.2.0) to "));
}

#[test]
fn refusals_exit_with_their_own_status() {
    // PUB-7e.
    let sandbox = Sandbox::new("install-refusals");
    let to = sandbox.dir.join("dest").display().to_string();
    let first_line = |run: &Run| run.stderr.lines().next().unwrap_or("").to_string();

    let run = sandbox.run("Linux", "x86_64", &["--bogus"], &[]);
    assert_eq!(
        (run.code, first_line(&run)),
        (2, "error unknown option --bogus".into())
    );
    let run = sandbox.run("Linux", "x86_64", &["--to"], &[]);
    assert_eq!(
        (run.code, first_line(&run)),
        (2, "error option --to requires a value".into())
    );
    let run = sandbox.run(
        "Linux",
        "x86_64",
        &["--version", "1;true", "--to", &to],
        &[],
    );
    assert_eq!(
        (run.code, run.stderr.as_str()),
        (2, "error invalid version 1;true\n")
    );
    let run = sandbox.run(
        "Linux",
        "x86_64",
        &["--version", "v0.1.0", "--target", "../x", "--to", &to],
        &[],
    );
    assert_eq!(
        (run.code, run.stderr.as_str()),
        (2, "error invalid target ../x\n")
    );
    assert!(run.fetched.is_empty(), "{:?}", run.fetched);

    // A release with no archive for the target exits 4.
    let run = sandbox.run(
        "Darwin",
        "arm64",
        &["--version", "v0.1.0", "--to", &to],
        &[],
    );
    assert_eq!(run.code, 4);
    assert!(
        run.stderr.ends_with(
            "error no archive westering-v0.1.0-aarch64-apple-darwin.tar.gz in release v0.1.0, \
             see https://github.com/david-engelmann/westering/releases\n"
        ),
        "{}",
        run.stderr
    );
    assert!(!sandbox.dir.join("dest").exists());
}
