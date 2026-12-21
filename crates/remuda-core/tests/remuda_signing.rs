//! remuda-core's own macOS release signing, without production credentials:
//! the pinned certificate is the same everywhere, the script signs with it and
//! refuses anything else, and tags use it while PR and manual builds stay ad-hoc.
#![cfg(unix)]

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = common::test_tmp().join(format!(
            "rc-remuda-signing-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir(&root).unwrap();
        Self { root }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn stub(s: &Scratch, name: &str, body: &str) {
    let path = s.root.join("tools").join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, format!("#!/bin/sh\nprintf '%s\\n' \"{name} $*\" >> \"$CALLS\"\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn read(path: &str) -> String {
    std::fs::read_to_string(format!("{ROOT}/{path}")).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The 40-hex SHA-1 that follows a marker in a file.
fn pinned_after(text: &str, marker: &str) -> String {
    let rest = &text[text.find(marker).unwrap_or_else(|| panic!("no {marker:?} in the file")) + marker.len()..];
    let rest = rest.strip_prefix("\\\"").or_else(|| rest.strip_prefix('"')).unwrap_or(rest);
    let hash: String = rest.chars().take(40).collect();
    assert!(
        hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "after {marker:?}: {hash:?} is not a lowercase SHA-1"
    );
    hash
}

fn run(s: &Scratch, script: &Path, args: &[&Path], env: &[(&str, Option<&str>)]) -> Output {
    let mut cmd = Command::new("bash");
    cmd.arg(script)
        .args(args)
        .env("PATH", format!("{}:{}", s.root.join("tools").display(), std::env::var("PATH").unwrap()))
        .env("CALLS", s.root.join("calls"))
        .env("TMPDIR", s.root.join("tmp"))
        .env_remove("REMUDA_SIGNING_P12")
        .env_remove("REMUDA_SIGNING_PASSWORD")
        .env_remove("APPLE_CERTIFICATE_P12")
        .env_remove("APPLE_CERTIFICATE_PASSWORD");
    std::fs::create_dir_all(s.root.join("tmp")).unwrap();
    for (key, value) in env {
        match value {
            Some(value) => cmd.env(key, value),
            None => cmd.env_remove(key),
        };
    }
    cmd.output().unwrap()
}

fn calls(s: &Scratch) -> String {
    std::fs::read_to_string(s.root.join("calls")).unwrap_or_default()
}

fn signing_stubs(s: &Scratch, identity_hash: &str) {
    stub(
        s,
        "security",
        &format!(
            "case \"$1\" in\nlist-keychains) if [ $# = 3 ]; then echo '\"/test/login.keychain-db\"'; fi ;;\nfind-identity) echo '  1) {identity_hash} \"remuda-core release signing\" (CSSMERR_TP_NOT_TRUSTED)' ;;\nesac"
        ),
    );
    stub(s, "codesign", "exit 0");
}

#[test]
fn the_pinned_certificate_is_the_same_everywhere() {
    let rust = pinned_after(&read("crates/remuda-core/src/platform/macos_bundle.rs"), "certificate leaf = H");
    let installer = pinned_after(&read("distribution/install.sh"), "certificate leaf = H");
    let script = read("scripts/remuda-mac-sign");
    let pinned = script
        .lines()
        .find_map(|line| line.strip_prefix("PINNED="))
        .expect("remuda-mac-sign pins the certificate in PINNED=")
        .trim();
    assert_eq!(rust, installer, "macos_bundle.rs and distribution/install.sh pin different certificates");
    assert_eq!(rust, pinned, "macos_bundle.rs and remuda-mac-sign pin different certificates");
    assert!(script.contains("certificate leaf = H"), "remuda-mac-sign's post-sign requirement does not pin the leaf");
}

#[test]
fn remuda_mac_sign_refuses_without_the_certificate() {
    let s = Scratch::new();
    signing_stubs(&s, "77655830054AD9670435C629B236501214755D6F");
    let out =
        run(&s, &Path::new(ROOT).join("scripts/remuda-mac-sign"), &[Path::new("/nonexistent/remuda core.app")], &[]);
    assert!(!out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("missing REMUDA_SIGNING_P12"), "{out:?}");
    assert!(!calls(&s).contains("codesign --force"), "codesign ran without the certificate: {}", calls(&s));
}

#[test]
fn remuda_mac_sign_signs_with_the_pinned_identity_and_checks_it() {
    let pinned = pinned_after(&read("crates/remuda-core/src/platform/macos_bundle.rs"), "certificate leaf = H");
    let upper = pinned.to_ascii_uppercase();
    let script = Path::new(ROOT).join("scripts/remuda-mac-sign");
    for (bundle, signs) in [(true, 2), (false, 1)] {
        let s = Scratch::new();
        signing_stubs(&s, &upper);
        let target = if bundle {
            let app = s.root.join("remuda core.app");
            let exe = app.join("Contents/MacOS/remuda-core");
            std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
            std::fs::write(&exe, "exe").unwrap();
            app
        } else {
            let file = s.root.join("remuda-core");
            std::fs::write(&file, "exe").unwrap();
            file
        };
        let out = run(
            &s,
            &script,
            &[&target],
            &[("REMUDA_SIGNING_P12", Some("dGVzdA==")), ("REMUDA_SIGNING_PASSWORD", Some("test-password"))],
        );
        assert!(out.status.success(), "bundle={bundle}: {out:?}");
        let log = calls(&s);
        let forced: Vec<&str> = log.lines().filter(|line| line.starts_with("codesign --force")).collect();
        assert_eq!(forced.len(), signs, "bundle={bundle}: {log}");
        if bundle {
            assert!(forced[0].ends_with("/remuda core.app/Contents/MacOS/remuda-core"), "{log}");
        }
        for sign in &forced {
            for option in [
                "--options runtime",
                "--entitlements ",
                "macos-entitlements.plist",
                "--identifier dev.mardeus.remuda-core",
                "--timestamp=none",
                &format!("--sign {pinned}"),
            ] {
                assert!(sign.contains(option), "{option} missing: {sign}");
            }
        }
        let requirement = format!("=identifier \"dev.mardeus.remuda-core\" and certificate leaf = H\"{pinned}\"");
        let verify = format!("codesign --verify --strict -R {requirement}");
        assert!(log.lines().any(|line| line.starts_with(&verify)), "not verified against the pin: {log}");
        assert!(log.contains("security delete-keychain"), "{log}");
        assert!(!log.contains("sudo"), "{log}");
    }
}

#[test]
fn remuda_mac_sign_refuses_a_certificate_that_is_not_pinned() {
    let s = Scratch::new();
    signing_stubs(&s, "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
    let target = s.root.join("remuda-core");
    std::fs::write(&target, "exe").unwrap();
    let out = run(
        &s,
        &Path::new(ROOT).join("scripts/remuda-mac-sign"),
        &[&target],
        &[("REMUDA_SIGNING_P12", Some("dGVzdA==")), ("REMUDA_SIGNING_PASSWORD", Some("test-password"))],
    );
    assert!(!out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("not the pinned one"), "{out:?}");
    assert!(!calls(&s).contains("codesign --force"), "another certificate signed: {}", calls(&s));
}

#[test]
fn the_release_workflow_signs_tags_with_our_certificate_and_the_rest_ad_hoc() {
    let workflow = read(".github/workflows/remuda-release.yml");
    for target in ["remuda core.app", "remuda-core"] {
        assert!(
            workflow.contains(&format!("scripts/remuda-mac-sign 'target/${{{{ matrix.target }}}}/release/{target}'")),
            "tags do not sign {target} with remuda-mac-sign"
        );
        assert!(
            workflow.contains(&format!("scripts/mac-sign 'target/${{{{ matrix.target }}}}/release/{target}'")),
            "PR and manual builds do not sign {target} ad-hoc"
        );
    }
    assert!(workflow.contains("secrets.REMUDA_SIGNING_P12"), "the release environment's certificate is not passed");
    assert!(workflow.contains("secrets.REMUDA_SIGNING_PASSWORD"), "the certificate password is not passed");
    assert!(
        workflow.contains(
            "environment: ${{ github.event_name == 'push' && github.ref_type == 'tag' && 'release' || 'build' }}"
        ),
        "the secrets are not kept to a tag's release environment"
    );
    assert!(
        workflow.contains("if: runner.os == 'macOS' && env.SIGNED != 'true'"),
        "an ad-hoc build is not limited to PR and manual runs"
    );
    assert!(
        workflow.contains("if: runner.os == 'macOS' && env.SIGNED == 'true'"),
        "the certificate is not limited to tag builds"
    );
}
