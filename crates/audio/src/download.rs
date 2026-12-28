//! Gets ffmpeg for people who don't have it, so that every station plays without
//! anyone having to install anything.
//!
//! For Macs and Linux the builds come from Martin Riedl's build server
//! (ffmpeg.martin-riedl.de): a zip with one program in it. The Mac builds are signed with
//! his Apple Developer ID. He has none for Windows: that one comes from the Shaka Player
//! project, which builds it on GitHub for everyone to see
//! (github.com/shaka-project/static-ffmpeg-binaries). It's the program itself, not a zip.
//! The builds most people use on Windows are two to four times as big.
//!
//! The app downloads a fixed version and checks it against the SHA-256 written below, so a
//! file that was changed on the server is refused. Moving to a newer ffmpeg means changing
//! the addresses and the checksums here. On a computer without a build, [`ffmpeg`] says so
//! and people install ffmpeg themselves.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use termamp_core::stream;

use crate::ffmpeg::NAME;

/// One download: where it is, a zip or the program itself, and its SHA-256, as the build
/// server publishes it.
struct Build {
    url: &'static str,
    sha256: &'static str,
}

/// ffmpeg 9.1 (8.1.2 on Windows) for this computer, if there's a build for it.
const BUILD: Option<Build> = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some(Build {
        url: "https://ffmpeg.martin-riedl.de/download/macos/arm64/1795207104_9.1/ffmpeg.zip",
        sha256: "1f66e9a690a7f1c9e60b012379f8869c11818d1797f45b21dbb2f2564ba61ae1",
    })
} else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
    Some(Build {
        url: "https://ffmpeg.martin-riedl.de/download/macos/amd64/1795212433_9.1/ffmpeg.zip",
        sha256: "35b3d82cccc2c1d644d49d15f5e57eb913a08ef68f798042c90eecec62c51f1e",
    })
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some(Build {
        url: "https://ffmpeg.martin-riedl.de/download/linux/amd64/1795205506_9.1/ffmpeg.zip",
        sha256: "707d4fa675932cc310e39e1506ac9224049786119689e345fed1c453a8a0896e",
    })
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    Some(Build {
        url: "https://ffmpeg.martin-riedl.de/download/linux/arm64/1795204341_9.1/ffmpeg.zip",
        sha256: "e42242dd20b01cf9fe6cff1902b6e5e72be07c2b551d95abc8f332cdb0ff7d86",
    })
} else if cfg!(all(windows, target_arch = "x86_64")) {
    Some(Build {
        url: "https://github.com/shaka-project/static-ffmpeg-binaries/releases/download/n8.1.2-2/ffmpeg-win-x64.exe",
        sha256: "e86f2793c73ae6ab4256428a7b5a75a3d323fcd743a7272a948e77f916a87da0",
    })
} else {
    None
};

/// Whether there's an ffmpeg to download for this computer.
pub fn available() -> bool {
    BUILD.is_some()
}

/// The ffmpeg downloaded into `folder` before, if it's there.
pub fn ffmpeg_in(folder: &Path) -> Option<PathBuf> {
    let path = folder.join(NAME);
    path.is_file().then_some(path)
}

/// Downloads ffmpeg into `folder` and returns where it is. `progress` hears how far it
/// got, in percent. It's about 30 MB, or 50 on Windows: call it on a thread of its own.
pub fn ffmpeg(folder: &Path, mut progress: impl FnMut(u8)) -> Result<PathBuf> {
    let build = BUILD.context("there's no ffmpeg to download for this computer")?;
    fs::create_dir_all(folder).with_context(|| format!("could not create {}", folder.display()))?;
    let file = folder.join("ffmpeg.download");
    let result = download(&build, &file, &mut progress)
        .and_then(|()| if build.url.ends_with(".zip") { unpack(&file, folder) } else { put_in_place(&file, folder) });
    let _ = fs::remove_file(&file); // a zip is only needed until it's unpacked
    result
}

/// Downloads the build into the file `to`, and makes sure it's the file it should be.
fn download(build: &Build, to: &Path, progress: &mut impl FnMut(u8)) -> Result<()> {
    // The streams' client: no limit on the whole download, but it gives up when the
    // server goes quiet.
    let agent = stream::stream_agent();
    let server = build.url.split('/').nth(2).unwrap_or_default();
    let mut response = agent.get(build.url).call().with_context(|| format!("could not reach {server}"))?;
    let size = response.body().content_length();
    let mut body = response.body_mut().as_reader();
    let mut file = File::create(to).with_context(|| format!("could not write {}", to.display()))?;
    let mut sha256 = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    let mut received = 0;
    let mut percent = 0;
    loop {
        let n = match body.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error).context("the download stopped"),
        };
        sha256.update(&buffer[..n]);
        file.write_all(&buffer[..n]).with_context(|| format!("could not write {}", to.display()))?;
        received += n as u64;
        if let Some(size) = size {
            let now = (received * 100 / size.max(1)).min(100) as u8;
            if now != percent {
                percent = now;
                progress(percent);
            }
        }
    }
    if format!("{:x}", sha256.finalize()) != build.sha256 {
        bail!("the download wasn't the file it should be, so it wasn't used");
    }
    Ok(())
}

/// Takes ffmpeg out of the zip, into `folder`.
fn unpack(zip: &Path, folder: &Path) -> Result<PathBuf> {
    let file = File::open(zip).with_context(|| format!("could not read {}", zip.display()))?;
    let mut archive = zip::ZipArchive::new(file).context("the download isn't a zip")?;
    let mut program = archive.by_name(NAME).context("there's no ffmpeg in the download")?;
    // Unpack beside it, then rename: so there's never half an ffmpeg in its place.
    let part = folder.join("ffmpeg.part");
    let mut out = File::create(&part).with_context(|| format!("could not write {}", part.display()))?;
    io::copy(&mut program, &mut out).context("could not unpack ffmpeg")?;
    drop(out);
    put_in_place(&part, folder)
}

/// Gives the program, whole now, its name in `folder`, and lets it run.
fn put_in_place(program: &Path, folder: &Path) -> Result<PathBuf> {
    make_runnable(program)?;
    let path = folder.join(NAME);
    fs::rename(program, &path).with_context(|| format!("could not write {}", path.display()))?;
    Ok(path)
}

/// On macOS and Linux a file runs as a program only when it's marked so.
#[cfg(unix)]
fn make_runnable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).context("could not make ffmpeg runnable")
}

#[cfg(not(unix))]
fn make_runnable(_path: &Path) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use zip::write::SimpleFileOptions;

    use super::*;

    /// A new, empty folder for one test.
    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("termamp-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn unpacks_ffmpeg_and_lets_it_run() {
        let folder = scratch("unpack");
        let zip = folder.join("ffmpeg.download");
        let mut writer = zip::ZipWriter::new(File::create(&zip).unwrap());
        writer.start_file(NAME, SimpleFileOptions::default()).unwrap();
        writer.write_all(b"not really ffmpeg").unwrap();
        writer.finish().unwrap();

        assert_eq!(ffmpeg_in(&folder), None);
        let path = unpack(&zip, &folder).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"not really ffmpeg");
        assert_eq!(ffmpeg_in(&folder).as_ref(), Some(&path));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o755);
        }
        fs::remove_dir_all(&folder).unwrap();
    }

    /// On Windows the download is the program itself.
    #[test]
    fn puts_a_program_in_its_place() {
        let folder = scratch("program");
        let download = folder.join("ffmpeg.download");
        fs::write(&download, b"not really ffmpeg").unwrap();
        let path = put_in_place(&download, &folder).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"not really ffmpeg");
        assert_eq!(ffmpeg_in(&folder), Some(path));
        assert!(!download.exists());
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn refuses_a_zip_without_ffmpeg() {
        let folder = scratch("no-ffmpeg");
        let zip = folder.join("ffmpeg.download");
        let mut writer = zip::ZipWriter::new(File::create(&zip).unwrap());
        writer.start_file("something-else", SimpleFileOptions::default()).unwrap();
        writer.finish().unwrap();
        assert!(unpack(&zip, &folder).is_err());
        assert_eq!(ffmpeg_in(&folder), None);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn has_a_build_for_each_system() {
        if cfg!(any(target_arch = "x86_64", all(unix, target_arch = "aarch64"))) {
            let build = BUILD.unwrap();
            assert!(build.url.starts_with("https://") && build.sha256.len() == 64);
        }
    }

    /// Downloads the real thing (30 to 50 MB) and checks it. It doesn't run it.
    #[test]
    #[ignore = "downloads ffmpeg"]
    fn downloads_ffmpeg() {
        let folder = scratch("download");
        let mut seen = Vec::new();
        let path = ffmpeg(&folder, |percent| seen.push(percent)).unwrap();
        assert_eq!(seen.last(), Some(&100));
        assert!(fs::metadata(&path).unwrap().len() > 10_000_000);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1, "only ffmpeg is left");
        fs::remove_dir_all(&folder).unwrap();
    }

    /// The same download, expecting another checksum: it's refused.
    #[test]
    #[ignore = "downloads ffmpeg"]
    fn refuses_a_download_that_doesnt_match() {
        let folder = scratch("mismatch");
        let build = Build {
            url: BUILD.unwrap().url,
            sha256: "0000000000000000000000000000000000000000000000000000000000000000",
        };
        let error = download(&build, &folder.join("ffmpeg.download"), &mut |_| {}).unwrap_err();
        assert!(error.to_string().contains("wasn't the file it should be"), "{error}");
        fs::remove_dir_all(&folder).unwrap();
    }
}
