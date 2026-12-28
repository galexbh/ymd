//! Pulling named executables out of downloaded archives. Blocking; call from
//! `spawn_blocking`. Only the wanted executables are written, always as
//! `<dest>/<file name>`, so archive paths can never escape `dest`. Owner: A.

use super::catalog::ArchiveKind;
use anyhow::{bail, Context};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Last path component of an archive entry name (handles `/` and `\`).
fn file_name(entry: &str) -> &str {
    entry.rsplit(['/', '\\']).next().unwrap_or(entry)
}

fn in_bin_dir(entry: &str) -> bool {
    let mut parts = entry.rsplit(['/', '\\']);
    parts.next();
    parts.next() == Some("bin")
}

/// Tracks which wanted file each entry satisfies; an entry inside a `bin/` directory wins
/// over one found elsewhere (FFmpeg-Builds keep executables in `*/bin/`).
struct Picker<'a> {
    wanted: &'a [String],
    dest: &'a Path,
    taken: HashMap<String, bool>,
}

impl<'a> Picker<'a> {
    fn new(wanted: &'a [String], dest: &'a Path) -> Self {
        Self {
            wanted,
            dest,
            taken: HashMap::new(),
        }
    }

    /// File name to write this entry to, if it should be taken.
    fn want(&self, entry: &str) -> Option<String> {
        let name = file_name(entry);
        if !self.wanted.iter().any(|w| w == name) {
            return None;
        }
        match self.taken.get(name) {
            Some(true) => None,
            Some(false) if !in_bin_dir(entry) => None,
            _ => Some(name.to_string()),
        }
    }

    fn write(&mut self, entry: &str, name: String, reader: &mut dyn Read) -> io::Result<()> {
        let out = self.dest.join(&name);
        let mut f = File::create(&out)?;
        io::copy(reader, &mut f)?;
        f.sync_all()?;
        self.taken.insert(name, in_bin_dir(entry));
        Ok(())
    }

    fn finish(self) -> anyhow::Result<Vec<PathBuf>> {
        let mut out = Vec::new();
        for w in self.wanted {
            if !self.taken.contains_key(w) {
                bail!("archive does not contain {w}");
            }
            out.push(self.dest.join(w));
        }
        Ok(out)
    }
}

/// An archive that can be read for as long as somebody wants what it has. Here, and not between
/// files, because going past a large one that is not taken needs time too.
struct WhileWanted<'a> {
    archive: File,
    still_wanted: &'a dyn Fn() -> bool,
}

impl Read for WhileWanted<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if !(self.still_wanted)() {
            return Err(io::Error::other("nobody wants it any more"));
        }
        self.archive.read(buf)
    }
}

impl Seek for WhileWanted<'_> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.archive.seek(to)
    }
}

/// Extract the files named in `wanted` (exact file names, e.g. `ffmpeg.exe`) from `archive`
/// into `dest`. Returns their paths in `wanted` order. It takes a while: once it is not
/// `still_wanted`, it stops with an error.
pub fn extract(
    archive: &Path,
    kind: ArchiveKind,
    wanted: &[String],
    dest: &Path,
    still_wanted: &dyn Fn() -> bool,
) -> anyhow::Result<Vec<PathBuf>> {
    std::fs::create_dir_all(dest)?;
    let mut picker = Picker::new(wanted, dest);
    let open = || -> anyhow::Result<BufReader<WhileWanted>> {
        let file = File::open(archive).with_context(|| format!("open {}", archive.display()))?;
        Ok(BufReader::new(WhileWanted {
            archive: file,
            still_wanted,
        }))
    };
    match kind {
        ArchiveKind::Raw => bail!("raw assets are not archives"),
        ArchiveKind::Zip => {
            let mut zip = zip::ZipArchive::new(open()?).context("not a valid zip archive")?;
            for i in 0..zip.len() {
                let mut entry = zip.by_index(i)?;
                if !entry.is_file() {
                    continue;
                }
                let entry_name = entry.name()?.to_string();
                if let Some(name) = picker.want(&entry_name) {
                    picker.write(&entry_name, name, &mut entry)?;
                }
            }
        }
        ArchiveKind::TarXz => {
            let mut tar = tar::Archive::new(xz2::read::XzDecoder::new(open()?));
            extract_tar(&mut tar, &mut picker)?;
        }
        ArchiveKind::TarGz => {
            let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(open()?));
            extract_tar(&mut tar, &mut picker)?;
        }
    }
    picker.finish()
}

fn extract_tar<R: Read>(tar: &mut tar::Archive<R>, picker: &mut Picker) -> anyhow::Result<()> {
    for entry in tar.entries().context("not a valid tar archive")? {
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let entry_name = entry.path()?.to_string_lossy().into_owned();
        if let Some(name) = picker.want(&entry_name) {
            picker.write(&entry_name, name, &mut entry)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// To its end.
    fn extract(
        archive: &Path,
        kind: ArchiveKind,
        wanted: &[String],
        dest: &Path,
    ) -> anyhow::Result<Vec<PathBuf>> {
        super::extract(archive, kind, wanted, dest, &|| true)
    }

    fn wanted(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut z = zip::ZipWriter::new(File::create(path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        for (name, data) in files {
            z.start_file(*name, opts).unwrap();
            z.write_all(data).unwrap();
        }
        z.finish().unwrap();
    }

    fn make_tar<W: Write>(w: W, files: &[(&str, &[u8])]) -> W {
        let mut b = tar::Builder::new(w);
        for (name, data) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o755);
            h.set_cksum();
            b.append_data(&mut h, name, *data).unwrap();
        }
        b.into_inner().unwrap()
    }

    #[test]
    fn zip_picks_bin_entries() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("a.zip");
        make_zip(
            &zip,
            &[
                ("pkg/doc/ffmpeg", b"doc"),
                ("pkg/bin/ffmpeg", b"FF"),
                ("pkg/bin/ffprobe", b"FP"),
                ("pkg/bin/ffplay", b"no"),
            ],
        );
        let out = dir.path().join("out");
        let got = extract(
            &zip,
            ArchiveKind::Zip,
            &wanted(&["ffmpeg", "ffprobe"]),
            &out,
        )
        .unwrap();
        assert_eq!(std::fs::read(&got[0]).unwrap(), b"FF");
        assert_eq!(std::fs::read(&got[1]).unwrap(), b"FP");
        assert!(!out.join("ffplay").exists());
    }

    #[test]
    fn tar_xz_and_gz() {
        let dir = tempfile::tempdir().unwrap();
        let files: &[(&str, &[u8])] = &[("x/bin/tool", b"T1"), ("x/README", b"r")];

        let xz = dir.path().join("a.tar.xz");
        let enc = make_tar(
            xz2::write::XzEncoder::new(File::create(&xz).unwrap(), 6),
            files,
        );
        enc.finish().unwrap();
        let got = extract(
            &xz,
            ArchiveKind::TarXz,
            &wanted(&["tool"]),
            &dir.path().join("o1"),
        )
        .unwrap();
        assert_eq!(std::fs::read(&got[0]).unwrap(), b"T1");

        let gz = dir.path().join("a.tar.gz");
        let enc = make_tar(
            flate2::write::GzEncoder::new(File::create(&gz).unwrap(), Default::default()),
            files,
        );
        enc.finish().unwrap();
        let got = extract(
            &gz,
            ArchiveKind::TarGz,
            &wanted(&["tool"]),
            &dir.path().join("o2"),
        )
        .unwrap();
        assert_eq!(std::fs::read(&got[0]).unwrap(), b"T1");
    }

    #[test]
    fn an_extraction_nobody_wants_stops() {
        const SIZE: usize = 1_000_000;
        let dir = tempfile::tempdir().unwrap();
        // It can't be made smaller, so it takes many reads.
        let noise = |seed: u32| -> Vec<u8> {
            let next = |x: &mut u32, _| {
                *x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                Some((*x >> 24) as u8)
            };
            (0..SIZE).scan(seed, next).collect()
        };
        let (first, second) = (noise(1), noise(2));
        let files: &[(&str, &[u8])] = &[("x/bin/first", &first), ("x/bin/second", &second)];
        let at = |name: &str| dir.path().join(name);
        make_zip(&at("a.zip"), files);
        let xz = File::create(at("a.tar.xz")).unwrap();
        make_tar(xz2::write::XzEncoder::new(xz, 0), files)
            .finish()
            .unwrap();
        let gz = File::create(at("a.tar.gz")).unwrap();
        make_tar(flate2::write::GzEncoder::new(gz, Default::default()), files)
            .finish()
            .unwrap();

        for (archive, kind) in [
            ("a.zip", ArchiveKind::Zip),
            ("a.tar.xz", ArchiveKind::TarXz),
            ("a.tar.gz", ArchiveKind::TarGz),
        ] {
            // A tar has to be read past the first one to take the second one.
            for name in ["first", "second"] {
                let out = at(&format!("{archive}-{name}"));
                let asked = std::cell::Cell::new(0);
                let still_wanted = || {
                    asked.set(asked.get() + 1);
                    asked.get() < 20
                };
                let names = wanted(&[name]);
                super::extract(&at(archive), kind, &names, &out, &still_wanted).unwrap_err();
                let written = std::fs::metadata(out.join(name)).map_or(0, |file| file.len());
                assert!(written < SIZE as u64, "{archive}: {name} is whole");
                assert!(asked.get() < 25, "{archive}: it went on with {name}");
            }
        }
    }

    #[test]
    fn missing_binary_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("a.zip");
        make_zip(&zip, &[("tool", b"d")]);
        let err = extract(
            &zip,
            ArchiveKind::Zip,
            &wanted(&["nope"]),
            &dir.path().join("o"),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("nope"), "{err}");
        let not_zip = dir.path().join("b.zip");
        std::fs::write(&not_zip, b"garbage").unwrap();
        assert!(extract(
            &not_zip,
            ArchiveKind::Zip,
            &wanted(&["x"]),
            &dir.path().join("o")
        )
        .is_err());
    }

    #[test]
    fn traversal_names_stay_in_dest() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("a.zip");
        make_zip(&zip, &[("../../evil/tool", b"E")]);
        let out = dir.path().join("out");
        let got = extract(&zip, ArchiveKind::Zip, &wanted(&["tool"]), &out).unwrap();
        assert_eq!(got[0], out.join("tool"));
    }
}
