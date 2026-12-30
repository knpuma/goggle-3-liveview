use crate::engine::{Res, err, home, quiet};
use sha2::{Digest, Sha256};
use std::{
    fs::OpenOptions,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
};
const REPO: &str = "knpuma/goggle-3-liveview";
const PACKAGE: &str = if cfg!(target_os = "macos") {
    "FPV-Studio-Mac-Universal.dmg"
} else if cfg!(target_arch = "aarch64") {
    "FPV-Studio-Windows-arm64.zip"
} else {
    "FPV-Studio-Windows-x64.zip"
};
fn curl(url: &str, limit: usize, mut sink: impl Write) -> Res<()> {
    let mut c = Command::new(if cfg!(windows) {
        r"C:\Windows\System32\curl.exe"
    } else {
        "/usr/bin/curl"
    });
    let mut proc = quiet(&mut c)
        .args([
            "-q",
            "--fail",
            "--silent",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "10",
            "--max-time",
            "300",
            "--max-filesize",
            &limit.to_string(),
            url,
        ])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(err)?;
    let size = std::io::copy(
        &mut proc.stdout.take().unwrap().take(limit as u64 + 1),
        &mut sink,
    );
    let status = proc.wait().map_err(err)?;
    if !status.success() || size.map_err(err)? > limit as u64 {
        return Err(format!("GitHub · {status}"));
    }
    Ok(())
}
fn version(s: &str) -> Option<[u32; 3]> {
    let mut v = s.split('.');
    let n = [
        v.next()?.parse().ok()?,
        v.next()?.parse().ok()?,
        v.next()?.parse().ok()?,
    ];
    (s == format!("{}.{}.{}", n[0], n[1], n[2])).then_some(n)
}
pub fn check() -> Res<Option<String>> {
    let mut bytes = Vec::new();
    curl(
        &format!("https://api.github.com/repos/{REPO}/releases/latest"),
        2_000_000,
        &mut bytes,
    )?;
    let json: serde_json::Value = serde_json::from_slice(&bytes).map_err(err)?;
    let tag = json["tag_name"]
        .as_str()
        .and_then(|v| v.strip_prefix('v'))
        .ok_or("GitHub")?;
    if version(tag).ok_or("GitHub")? <= version(env!("CARGO_PKG_VERSION")).unwrap() {
        return Ok(None);
    }
    for file in [PACKAGE, "SHA256SUMS.txt"] {
        if !json["assets"]
            .as_array()
            .is_some_and(|a| a.iter().any(|f| f["name"] == file))
        {
            return Err(file.to_string());
        }
    }
    Ok(Some(tag.to_string()))
}
pub fn download(tag: &str) -> Res<PathBuf> {
    download_to(tag, &home().join("Downloads"))
}
fn download_to(tag: &str, dir: &std::path::Path) -> Res<PathBuf> {
    version(tag).ok_or("GitHub")?;
    let base = format!("https://github.com/{REPO}/releases/download/v{tag}");
    let mut bytes = Vec::new();
    curl(&format!("{base}/SHA256SUMS.txt"), 65536, &mut bytes)?;
    let sum = std::str::from_utf8(&bytes)
        .map_err(err)?
        .lines()
        .find_map(|line| {
            let (hash, name) = line.split_once(' ')?;
            (name.trim().trim_start_matches('*') == PACKAGE).then_some(hash)
        })
        .ok_or("SHA-256")?;
    std::fs::create_dir_all(&dir).map_err(err)?;
    let path = dir.join(format!("v{tag}-{PACKAGE}"));
    let tmp = dir.join(format!(".fpv-{}-{tag}.part", std::process::id()));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)
        .map_err(err)?;
    let result = (|| {
        curl(&format!("{base}/{PACKAGE}"), 600 * 1024 * 1024, &mut file)?;
        file.sync_all().map_err(err)?;
        drop(file);
        let mut hash = Sha256::new();
        let mut src = std::fs::File::open(&tmp).map_err(err)?;
        std::io::copy(&mut src, &mut hash).map_err(err)?;
        if format!("{:x}", hash.finalize()) != sum {
            return Err("SHA-256".to_string());
        }
        std::fs::hard_link(&tmp, &path).map_err(err)?;
        Ok(path)
    })();
    let _ = std::fs::remove_file(tmp);
    result
}
#[test]
fn stable_only() {
    assert!(version("0.10.0") > version("0.9.9"));
    for s in ["1.0", "1.2.3/../", "0.1.1-rc", "1.2.3.4"] {
        assert!(version(s).is_none())
    }
}
#[test]
#[ignore = "uses the official GitHub release endpoint"]
fn official_download() {
    let _ = check().unwrap();
    let dir = std::env::temp_dir().join(format!("fpv-update-check-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let result = download_to("0.7.4", &dir);
    let valid = result
        .as_ref()
        .is_ok_and(|f| f.metadata().is_ok_and(|m| m.len() > 1_000_000));
    std::fs::remove_dir_all(dir).unwrap();
    assert!(valid, "{result:?}")
}
