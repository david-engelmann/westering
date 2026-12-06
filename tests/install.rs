//! PUB-7. The installer, run against stand ins for curl and uname
//! so no test reaches the network. The curl stand in serves each
//! release file from a local directory by the last segment of the
//! URL it is asked for and records every URL in a log. It refuses a
//! call that lacks any flag PUB-7 requires, and it answers a missing
//! file the way curl -f does. The uname stand in answers the system
//! and machine the test names.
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
proto=''
tls=''
shorts=''
while [ \"$#\" -gt 0 ]; do
  case \"$1\" in
    -o) out=\"$2\"; shift 2 ;;
    --proto) proto=\"$2\"; shift 2 ;;
    --tlsv1.2) tls=yes; shift ;;
    https://*) url=\"$1\"; shift ;;
    --*) shift ;;
    -*) shorts=\"$shorts${1#-}\"; shift ;;
    *) shift ;;
  esac
done
missing=''
[ \"$proto\" = '=https' ] || missing=\"$missing --proto=https\"
[ \"$tls\" = yes ] || missing=\"$missing --tlsv1.2\"
for flag in f L s S; do
  case \"$shorts\" in
    *\"$flag\"*) ;;
    *) missing=\"$missing -$flag\" ;;
  esac
done
if [ -n \"$missing\" ]; then
  echo \"stand in curl: missing$missing\" >&2
  exit 98
fi
printf '%s\\n' \"$url\" >> \"$FAKE_LOG\"
name=\"${url##*/}\"
if [ -f \"$FAKE_RELEASE/$name\" ]; then
  cp \"$FAKE_RELEASE/$name\" \"$out\"
else
  echo 'curl: (22) The requested URL returned error: 404' >&2
  exit 22
fi
";

const UNAME: &str = "#!/bin/sh
case \"$1\" in
  -s) printf '%s\\n' \"$FAKE_OS\" ;;
  -m) printf '%s\\n' \"$FAKE_ARCH\" ;;
esac
";

/// A binary that answers status 0 to --help alone and status 2 to
/// anything else, as the real binary does with no arguments.
const RUNS: &str = "#!/bin/sh
if [ \"$#\" -eq 1 ] && [ \"$1\" = --help ]; then
  echo stand in westering
  exit 0
fi
exit 2
";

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
        self.run_with_home(os, arch, args, extra_env, true)
    }

    fn run_with_home(
        &self,
        os: &str,
        arch: &str,
        args: &[&str],
        extra_env: &[(&str, &str)],
        with_home: bool,
    ) -> Run {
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
            .env("TMPDIR", &self.dir)
            .env("FAKE_LOG", &log)
            .env("FAKE_RELEASE", self.release())
            .env("FAKE_OS", os)
            .env("FAKE_ARCH", arch);
        if with_home {
            command.env("HOME", self.home());
        }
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

    // A release with no archive for the target exits 4, and the
    // installer's own line follows the line curl prints.
    let run = sandbox.run(
        "Darwin",
        "arm64",
        &["--version", "v0.1.0", "--to", &to],
        &[],
    );
    assert_eq!(run.code, 4);
    assert_eq!(
        run.stderr,
        "curl: (22) The requested URL returned error: 404\n\
         error no archive westering-v0.1.0-aarch64-apple-darwin.tar.gz in release v0.1.0, \
         see https://github.com/david-engelmann/westering/releases\n"
    );
    assert!(!sandbox.dir.join("dest").exists());
}

#[test]
fn to_wins_over_the_install_dir_variable() {
    // PUB-7d.
    let sandbox = Sandbox::new("install-precedence");
    let archive = sandbox.publish("v0.1.0", "aarch64-apple-darwin", RUNS);
    sandbox.sums_for(&[&archive]);
    let to = sandbox.dir.join("flag");
    let variable = sandbox.dir.join("variable");
    let run = sandbox.run(
        "Darwin",
        "arm64",
        &["--version", "v0.1.0", "--to", &to.display().to_string()],
        &[("WESTERING_INSTALL_DIR", &variable.display().to_string())],
    );
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(to.join("westering").exists());
    assert!(!variable.exists());
}

#[test]
fn an_unset_home_needs_to_and_is_refused_without_it() {
    // PUB-7d. With HOME unset, --to still installs, and with neither
    // the installer refuses before any download.
    let sandbox = Sandbox::new("install-no-home");
    let archive = sandbox.publish("v0.1.0", "aarch64-apple-darwin", RUNS);
    sandbox.sums_for(&[&archive]);
    let to = sandbox.dir.join("dest");
    let to_text = to.display().to_string();
    let run = sandbox.run_with_home(
        "Darwin",
        "arm64",
        &["--version", "v0.1.0", "--to", &to_text],
        &[],
        false,
    );
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(to.join("westering").exists());
    let run = sandbox.run_with_home("Darwin", "arm64", &["--version", "v0.1.0"], &[], false);
    assert_eq!(run.code, 2);
    assert_eq!(
        run.stderr,
        "error HOME is not set, pass --to DIR to choose where to install\n"
    );
    assert!(run.fetched.is_empty(), "{:?}", run.fetched);
}

#[test]
fn the_version_comes_from_the_flag_then_the_variable_then_latest() {
    // PUB-7a. The variable names the version when the flag does not,
    // the flag wins over the variable, and latest from either source
    // reads the tag from the release record.
    let sandbox = Sandbox::new("install-version-sources");
    std::fs::write(
        sandbox.release().join("latest"),
        "{\"tag_name\": \"v0.2.0\"}\n",
    )
    .unwrap();
    let old = sandbox.publish("v0.1.0", "x86_64-unknown-linux-musl", RUNS);
    let new = sandbox.publish("v0.2.0", "x86_64-unknown-linux-musl", RUNS);
    sandbox.sums_for(&[&old, &new]);
    let to = sandbox.dir.join("dest").display().to_string();
    let api = "https://api.github.com/repos/david-engelmann/westering/releases/latest".to_string();

    let run = sandbox.run(
        "Linux",
        "x86_64",
        &["--to", &to],
        &[("WESTERING_VERSION", "0.1.0")],
    );
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(run.fetched[0], download("v0.1.0", &old));

    let run = sandbox.run(
        "Linux",
        "x86_64",
        &["--version", "0.1.0", "--to", &to],
        &[("WESTERING_VERSION", "0.2.0")],
    );
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(run.fetched[0], download("v0.1.0", &old));

    let run = sandbox.run(
        "Linux",
        "x86_64",
        &["--version", "latest", "--to", &to],
        &[],
    );
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(run.fetched[..2], [api.clone(), download("v0.2.0", &new)]);

    let run = sandbox.run(
        "Linux",
        "x86_64",
        &["--to", &to],
        &[("WESTERING_VERSION", "latest")],
    );
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(run.fetched[..2], [api, download("v0.2.0", &new)]);
}

#[test]
fn the_stand_ins_refuse_what_the_real_tools_would_refuse() {
    // The pins above lean on two stand ins, so each is shown here
    // refusing what PUB-7 says the installer must never rely on. The
    // curl stand in refuses a call without one of the required flags,
    // and the binary stand in answers status 2 to anything but --help.
    let sandbox = Sandbox::new("install-stand-ins");
    std::fs::write(sandbox.release().join("file"), "body").unwrap();
    let log = sandbox.dir.join("fetched.log");
    let call = |flags: &[&str]| {
        let out = sandbox.dir.join("out");
        std::fs::remove_file(&out).ok();
        let output = Command::new(sandbox.dir.join("bin/curl"))
            .args(flags)
            .arg("https://example.invalid/file")
            .arg("-o")
            .arg(&out)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("FAKE_LOG", &log)
            .env("FAKE_RELEASE", sandbox.release())
            .output()
            .unwrap();
        (output.status.code(), out.exists())
    };
    assert_eq!(
        call(&["--proto", "=https", "--tlsv1.2", "-fsSL"]),
        (Some(0), true)
    );
    for dropped in [
        &["--tlsv1.2", "-fsSL"][..],
        &["--proto", "=http", "--tlsv1.2", "-fsSL"][..],
        &["--proto", "=https", "-fsSL"][..],
        &["--proto", "=https", "--tlsv1.2", "-sSL"][..],
        &["--proto", "=https", "--tlsv1.2", "-fsS"][..],
        &["--proto", "=https", "--tlsv1.2", "-fSL"][..],
        &["--proto", "=https", "--tlsv1.2", "-fsL"][..],
    ] {
        assert_eq!(call(dropped), (Some(98), false), "{dropped:?}");
    }
    let binary = sandbox.dir.join("probe");
    write_executable(&binary, RUNS);
    let status = |args: &[&str]| Command::new(&binary).args(args).status().unwrap().code();
    assert_eq!(status(&["--help"]), Some(0));
    assert_eq!(status(&[]), Some(2));
    assert_eq!(status(&["--version"]), Some(2));
    assert_eq!(status(&["--help", "extra"]), Some(2));
}

fn symlink_system_tools(dest: &Path) {
    for tool in [
        "awk",
        "basename",
        "chmod",
        "cp",
        "gunzip",
        "gzip",
        "install",
        "mkdir",
        "mktemp",
        "rm",
        "sh",
        "shasum",
        "sha256sum",
        "tar",
    ] {
        for dir in ["/usr/bin", "/bin"] {
            let candidate = Path::new(dir).join(tool);
            if candidate.exists() {
                if tool == "shasum" {
                    // macOS /usr/bin/shasum dispatches by argv[0] / symlink path; delegate with exec.
                    write_executable(
                        &dest.join(tool),
                        &format!("#!/bin/sh\nexec \"{}\" \"$@\"\n", candidate.display()),
                    );
                } else {
                    std::os::unix::fs::symlink(&candidate, dest.join(tool)).unwrap();
                }
                break;
            }
        }
    }
}

const WGET: &str = "#!/bin/sh
https_only=no
tls=''
quiet=no
out=''
url=''
while [ \"$#\" -gt 0 ]; do
  case \"$1\" in
    --https-only) https_only=yes; shift ;;
    --secure-protocol=*) tls=\"${1#--secure-protocol=}\"; shift ;;
    -q) quiet=yes; shift ;;
    -O) out=\"$2\"; shift 2 ;;
    -qO) quiet=yes; out=\"$2\"; shift 2 ;;
    https://*) url=\"$1\"; shift ;;
    *) shift ;;
  esac
done
if [ \"$https_only\" != yes ] || [ \"$tls\" != TLSv1_2 ] || [ \"$quiet\" != yes ] || [ -z \"$out\" ] || [ -z \"$url\" ]; then
  echo \"stand in wget: missing tls/output flags\" >&2
  exit 97
fi
printf '%s\\n' \"$url\" >> \"$FAKE_LOG\"
name=\"${url##*/}\"
if [ -f \"$FAKE_RELEASE/$name\" ]; then
  cp \"$FAKE_RELEASE/$name\" \"$out\"
else
  exit 8
fi
";

#[test]
fn wget_fallback_enforces_tls_and_missing_downloaders_exit_1() {
    // HARD-15. Without curl, wget enforces --https-only --secure-protocol=TLSv1_2;
    // with neither curl nor wget, install.sh exits 1 with a clear error.
    let sandbox = Sandbox::new("install-wget");
    let nocurl = sandbox.dir.join("nocurl");
    std::fs::create_dir_all(&nocurl).unwrap();
    symlink_system_tools(&nocurl);
    write_executable(&nocurl.join("uname"), UNAME);

    let to = sandbox.dir.join("dest");
    let log = sandbox.dir.join("fetched.log");
    std::fs::write(&log, "").unwrap();
    let run_nocurl = |args: &[&str]| {
        let output = Command::new("sh")
            .arg(root().join("install.sh"))
            .args(args)
            .current_dir(&sandbox.dir)
            .env_clear()
            .env("PATH", &nocurl)
            .env("TMPDIR", &sandbox.dir)
            .env("HOME", sandbox.home())
            .env("FAKE_LOG", &log)
            .env("FAKE_RELEASE", sandbox.release())
            .env("FAKE_OS", "Linux")
            .env("FAKE_ARCH", "x86_64")
            .output()
            .expect("installer runs");
        (
            output.status.code().unwrap_or(-1),
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    };

    let (code, _, stderr) = run_nocurl(&["--version", "v0.2.0", "--to", &to.display().to_string()]);
    assert_eq!(code, 1);
    assert_eq!(stderr, "error curl or wget is required\n");

    write_executable(&nocurl.join("wget"), WGET);
    let archive = sandbox.publish("v0.2.0", "x86_64-unknown-linux-musl", RUNS);
    sandbox.sums_for(&[&archive]);
    let (code, stdout, stderr) =
        run_nocurl(&["--version", "v0.2.0", "--to", &to.display().to_string()]);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.starts_with("installed westering (v0.2.0) to "));
    assert_eq!(
        std::fs::read_to_string(&log)
            .unwrap()
            .lines()
            .collect::<Vec<_>>(),
        vec![
            download("v0.2.0", &archive),
            download("v0.2.0", "SHA256SUMS"),
        ]
    );
}

#[test]
fn latest_single_line_json_picks_first_tag_and_rejects_traversal_tokens() {
    // HARD-15. Single-line JSON resolves the first tag_name rather than the last,
    // and ., .. and leading - are rejected in version, target and API tags.
    let sandbox = Sandbox::new("install-tokens");
    let archive = sandbox.publish("v0.2.0", "aarch64-apple-darwin", RUNS);
    let decoy = sandbox.publish("v9.9.9", "aarch64-apple-darwin", RUNS);
    sandbox.sums_for(&[&archive, &decoy]);
    std::fs::write(
        sandbox.release().join("latest"),
        "{\"tag_name\":\"v0.2.0\",\"nested\":{\"tag_name\":\"v9.9.9\"}}\n",
    )
    .unwrap();
    let to = sandbox.dir.join("dest").display().to_string();
    let run = sandbox.run("Darwin", "arm64", &["--to", &to], &[]);
    assert_eq!(run.code, 0, "stderr: {}", run.stderr);
    assert_eq!(run.fetched[1], download("v0.2.0", &archive));

    for bad in [".", "..", "-v0.2.0"] {
        let r_ver = sandbox.run("Darwin", "arm64", &["--version", bad, "--to", &to], &[]);
        assert_eq!(r_ver.code, 2, "{bad}");
        assert_eq!(r_ver.stderr, format!("error invalid version {bad}\n"));
        assert!(r_ver.fetched.is_empty());

        let r_tgt = sandbox.run(
            "Darwin",
            "arm64",
            &["--version", "v0.2.0", "--target", bad, "--to", &to],
            &[],
        );
        assert_eq!(r_tgt.code, 2, "{bad}");
        assert_eq!(r_tgt.stderr, format!("error invalid target {bad}\n"));
        assert!(r_tgt.fetched.is_empty());
    }

    std::fs::write(sandbox.release().join("latest"), "{\"tag_name\":\"..\"}\n").unwrap();
    let r_api = sandbox.run("Darwin", "arm64", &["--to", &to], &[]);
    assert_eq!(r_api.code, 2);
    assert_eq!(r_api.stderr, "error invalid release tag ..\n");
    assert_eq!(
        r_api.fetched,
        vec!["https://api.github.com/repos/david-engelmann/westering/releases/latest"]
    );
}

#[test]
fn missing_latest_or_sha256sums_prints_error_and_cleans_workdir() {
    // HARD-15. Failures fetching releases/latest (exit 4) or SHA256SUMS (exit 3)
    // emit diagnostic error lines and clean up temporary directories on exit.
    let sandbox = Sandbox::new("install-errors");
    let entries_of = |dir: &Path| {
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };

    let to = sandbox.dir.join("dest").display().to_string();
    let run_latest = sandbox.run("Linux", "x86_64", &["--to", &to], &[]);
    assert_eq!(run_latest.code, 4);
    assert!(
        run_latest.stderr.contains("--version TAG"),
        "stderr: {}",
        run_latest.stderr
    );
    let after_fail = entries_of(&sandbox.dir);
    assert_eq!(
        after_fail,
        vec!["bin", "fetched.log", "home", "release", "stage"]
    );

    let _archive = sandbox.publish("v0.2.0", "x86_64-unknown-linux-musl", RUNS);
    let run_sums = sandbox.run(
        "Linux",
        "x86_64",
        &["--version", "v0.2.0", "--to", &to],
        &[],
    );
    assert_eq!(run_sums.code, 3);
    assert!(
        run_sums
            .stderr
            .contains("error could not download SHA256SUMS for release v0.2.0"),
        "stderr: {}",
        run_sums.stderr
    );
    assert_eq!(entries_of(&sandbox.dir), after_fail);
}

#[test]
fn equals_flags_trailing_slashes_leading_dash_star_sums_and_mingw() {
    // HARD-16. Supports --flag=val, strips trailing slashes, guards ${PATH:-},
    // passes -- to mkdir/install, accepts *filename SHA256SUMS, and hints on MSYS/MINGW.
    let sandbox = Sandbox::new("install-ux");
    let archive = sandbox.publish("v0.2.0", "x86_64-unknown-linux-musl", RUNS);
    let bytes = std::fs::read(sandbox.release().join(&archive)).unwrap();
    std::fs::write(
        sandbox.release().join("SHA256SUMS"),
        format!("{} *{archive}\n", sha256_hex(&bytes)),
    )
    .unwrap();

    // --flag=value forms plus multiple trailing slashes when destination is on PATH.
    let dest = sandbox.dir.join("my tools");
    std::fs::create_dir_all(&dest).unwrap();
    let bin_path = format!(
        "{}:{}:/usr/bin:/bin:/usr/sbin:/sbin",
        sandbox.dir.join("bin").display(),
        dest.display()
    );
    let slash_to = format!("--to={}///", dest.display());
    let output = Command::new("sh")
        .arg(root().join("install.sh"))
        .args([
            "--version=0.2.0",
            &slash_to,
            "--target=x86_64-unknown-linux-musl",
        ])
        .current_dir(&sandbox.dir)
        .env_clear()
        .env("PATH", &bin_path)
        .env("TMPDIR", &sandbox.dir)
        .env("HOME", sandbox.home())
        .env("FAKE_LOG", sandbox.dir.join("fetched.log"))
        .env("FAKE_RELEASE", sandbox.release())
        .env("FAKE_OS", "Linux")
        .env("FAKE_ARCH", "x86_64")
        .output()
        .expect("installer runs");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        stdout,
        format!(
            "installed westering (v0.2.0) to {}/westering\n",
            dest.display()
        )
    );
    assert!(dest.join("westering").exists());

    // Empty --flag= exits 2.
    for empty in ["--version=", "--to=", "--target="] {
        let run = sandbox.run("Linux", "x86_64", &[empty], &[]);
        assert_eq!(run.code, 2, "{empty}");
        assert!(run.stderr.starts_with("error option --"), "{}", run.stderr);
    }

    // Relative leading-dash destination works via --.
    let run_dash = sandbox.run(
        "Linux",
        "x86_64",
        &["--version", "0.2.0", "--to", "-dash-dest"],
        &[],
    );
    assert_eq!(run_dash.code, 0, "stderr: {}", run_dash.stderr);
    assert!(sandbox.dir.join("-dash-dest/westering").exists());

    // MSYS / MINGW / CYGWIN environments exit 1 with Windows zip / cargo hint.
    for os in ["MINGW64_NT-10.0", "MSYS_NT-10.0", "CYGWIN_NT-10.0"] {
        let run_win = sandbox.run(os, "x86_64", &["--version", "0.2.0"], &[]);
        assert_eq!(run_win.code, 1, "{os}");
        assert!(
            run_win
                .stderr
                .starts_with(&format!("error unsupported operating system {os},")),
            "stderr: {}",
            run_win.stderr
        );
        assert!(run_win.stderr.contains("cargo install westering --locked"));
    }

    let script = std::fs::read_to_string(root().join("install.sh")).unwrap();
    assert!(script.contains("${PATH:-}"));
    assert!(script.contains("mkdir -p -- "));
    assert!(script.contains("install -m 0755 -- "));
}
