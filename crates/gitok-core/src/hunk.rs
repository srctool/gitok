//! Bagian (hunk) sebuah patch, supaya bisa di-stage atau dibuang satu per satu.

use std::{path::Path, sync::Arc};

use crate::{
    diff,
    git::{self, GitError},
    status::{Area, Change, ChangeKind},
};

/// Letak sebuah hunk di salah satu sisi, seperti tertulis di baris `@@`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub old: Span,
    pub new: Span,
    /// Baris-barisnya tanpa baris `@@`, masing-masing diawali ` `, `-`, atau
    /// `+`. Byte yang bukan UTF-8 diganti, jadi ini hanya untuk dicocokkan.
    pub text: String,
    // Satu salinan per file untuk memeriksa ulang seleksi baris.
    patch: Arc<str>,
    selection: Option<Vec<bool>>,
}

impl Hunk {
    /// Satu nilai untuk setiap baris + atau - dalam urutan diff.
    pub fn select_lines(&self, selected: Vec<bool>) -> Option<Self> {
        let count = self
            .text
            .lines()
            .filter(|line| line.starts_with(['+', '-']))
            .count();
        if selected.len() != count || !selected.contains(&true) {
            return None;
        }
        Some(Self {
            selection: Some(selected),
            ..self.clone()
        })
    }

    pub fn selected_count(&self) -> usize {
        self.selection.as_ref().map_or_else(
            || {
                self.text
                    .lines()
                    .filter(|l| l.starts_with(['+', '-']))
                    .count()
            },
            |s| s.iter().filter(|v| **v).count(),
        )
    }

    pub(crate) fn reverse_patch(&self, repo: &Path, change: &Change) -> Result<Vec<u8>, GitError> {
        let stale = || GitError::Failed("The selected diff changed. Review it again.".into());
        let patch = diff::raw(repo, Area::Unstaged, change)?.ok_or_else(stale)?;
        if patch != self.patch.as_bytes() {
            return Err(stale());
        }
        if let Some(selected) = &self.selection
            && selected.contains(&false)
        {
            return line_patch(&patch, self, selected, true);
        }
        isolate(&patch, self, true).ok_or_else(stale)
    }

    /// Baris terakhirnya dihapus, jadi hanya ada di sisi lama.
    pub fn ends_with_deletion(&self) -> bool {
        self.text
            .lines()
            .rfind(|line| !line.starts_with('\\'))
            .is_some_and(|line| line.starts_with('-'))
    }
}

/// Bagian-bagian `patch` yang bisa dipilih satu per satu. Kosong untuk file
/// yang seluruhnya baru, dihapus, atau bentrok: di sana hanya filenya yang
/// bisa dipilih.
pub fn hunks(area: Area, change: &Change, patch: &str) -> Vec<Hunk> {
    let divisible = match area {
        Area::Conflicts => false,
        Area::Unstaged => change.kind == ChangeKind::Modified,
        Area::Staged => matches!(
            change.kind,
            ChangeKind::Modified | ChangeKind::Renamed | ChangeKind::Copied
        ),
    };
    if !divisible || change.is_submodule {
        return Vec::new();
    }
    split(patch.as_bytes())
        .map(|(_, parts)| {
            let patch: Arc<str> = patch.into();
            parts.iter().map(|part| part.hunk(patch.clone())).collect()
        })
        .unwrap_or_default()
}

/// Seperti [`crate::stage`], tetapi hanya satu bagian dari filenya.
pub fn stage_hunk(repo: &Path, change: &Change, hunk: &Hunk) -> Result<(), GitError> {
    apply(repo, Area::Unstaged, change, hunk, &["--cached"])
}

/// Seperti [`crate::unstage`], tetapi hanya satu bagian dari filenya.
pub fn unstage_hunk(repo: &Path, change: &Change, hunk: &Hunk) -> Result<(), GitError> {
    apply(repo, Area::Staged, change, hunk, &["--cached", "--reverse"])
}

/// Buang satu bagian yang belum di-stage dari file di folder kerja.
pub fn discard_hunk(repo: &Path, change: &Change, hunk: &Hunk) -> Result<(), GitError> {
    apply(repo, Area::Unstaged, change, hunk, &["--reverse"])
}

fn apply(
    repo: &Path,
    area: Area,
    change: &Change,
    hunk: &Hunk,
    mode: &[&str],
) -> Result<(), GitError> {
    // Dibaca ulang sebagai byte: yang tampil di layar sudah diubah ke UTF-8,
    // dan filenya bisa berubah sejak itu.
    let patch = diff::raw(repo, area, change)?.unwrap_or_default();
    let reverse = mode.contains(&"--reverse");
    if let Some(selected) = &hunk.selection {
        if !mode.contains(&"--cached") || patch != hunk.patch.as_bytes() {
            return Err(GitError::Failed(format!(
                "The diff for {} has changed. Review the file and select lines again.",
                change.path.display()
            )));
        }
        if selected.contains(&false) {
            return write_patch(repo, mode, line_patch(&patch, hunk, selected, reverse)?);
        }
    }
    let patch = isolate(&patch, hunk, reverse).ok_or_else(|| {
        GitError::Failed(format!(
            "This part of {} has changed since it was shown, so nothing was done. Look at it \
             again, then retry.",
            change.path.display()
        ))
    })?;
    write_patch(repo, mode, patch)
}

fn write_patch(repo: &Path, mode: &[&str], patch: Vec<u8>) -> Result<(), GitError> {
    let arguments = [
        "-c",
        "apply.ignoreWhitespace=no",
        "apply",
        // Konfigurasi pengguna bisa meminta spasi "diperbaiki", padahal yang
        // diminta adalah isi yang persis sama.
        "--whitespace=nowarn",
    ];
    git::write(repo, arguments.iter().chain(mode).chain(&["-"]), patch)
}

// Rakit ulang isi index untuk tiap blok penggantian. Pasangkan baris lama
// dan baru menurut posisi agar memilih pasangan pertama tidak memindahkannya
// ke bawah baris lama kedua. Pertahankan CR dan penanda tanpa LF terakhir.
fn line_patch(
    patch: &[u8],
    hunk: &Hunk,
    selected: &[bool],
    reverse: bool,
) -> Result<Vec<u8>, GitError> {
    let invalid = || {
        GitError::Failed(
            "These lines cannot be separated safely. Select both sides of the final line and retry."
                .into(),
        )
    };
    let (header, parts) = split(patch).ok_or_else(invalid)?;
    let part = parts
        .iter()
        .find(|part| {
            part.old == hunk.old && part.new == hunk.new && part.body == hunk.text.as_bytes()
        })
        .ok_or_else(invalid)?;
    let mut lines = hunk.text.split_inclusive('\n').peekable();
    let mut choices = selected.iter();
    let mut body = String::new();
    let mut count = 0;
    let mut ended = false;
    while let Some(line) = lines.peek() {
        if ended {
            return Err(invalid());
        }
        if line.starts_with(' ') {
            body.push_str(lines.next().unwrap());
            count += 1;
            if lines.peek().is_some_and(|l| l.starts_with('\\')) {
                body.push_str(lines.next().unwrap());
                ended = true;
            }
            continue;
        }
        let mut old = Vec::new();
        let mut new = Vec::new();
        while lines.peek().is_some_and(|line| !line.starts_with(' ')) {
            let line = lines.next().unwrap();
            let side = match line.as_bytes()[0] {
                b'-' => &mut old,
                b'+' => &mut new,
                _ => return Err(invalid()),
            };
            let marker = lines.next_if(|l| l.starts_with('\\'));
            side.push((&line[1..], marker, *choices.next().ok_or_else(invalid)?));
        }
        let mut result = Vec::new();
        for ix in 0..old.len().max(new.len()) {
            for (side, keep) in [(&old, reverse), (&new, !reverse)] {
                if let Some(&(text, marker, picked)) = side.get(ix)
                    && picked == keep
                {
                    if ended {
                        return Err(invalid());
                    }
                    result.push((text, marker, picked));
                    ended = marker.is_some();
                }
            }
        }
        count += result.len();
        let (before, after) = if reverse {
            (&result, &new)
        } else {
            (&old, &result)
        };
        for (prefix, side) in [('-', before), ('+', after)] {
            for (text, marker, _) in side {
                body.push(prefix);
                body.push_str(text);
                if let Some(marker) = marker {
                    body.push_str(marker);
                }
            }
        }
    }
    let mut partial = Part {
        old: part.old,
        new: part.new,
        body: body.as_bytes(),
    };
    if reverse {
        partial.old.count = count;
    } else {
        partial.new.count = count;
    }
    encode(header, &partial, reverse).ok_or_else(invalid)
}

struct Part<'a> {
    old: Span,
    new: Span,
    body: &'a [u8],
}

impl Part<'_> {
    fn hunk(&self, patch: Arc<str>) -> Hunk {
        Hunk {
            patch,
            selection: None,
            old: self.old,
            new: self.new,
            text: String::from_utf8_lossy(self.body).into_owned(),
        }
    }
}

/// Pecah patch satu file menjadi kepala dan bagian-bagiannya. `None` bila
/// isinya lebih dari satu file atau tidak dikenal.
fn split(patch: &[u8]) -> Option<(&[u8], Vec<Part<'_>>)> {
    let mut starts = Vec::new();
    let mut files = 0;
    let mut offset = 0;
    for line in patch.split_inclusive(|byte| *byte == b'\n') {
        // Isi file selalu diawali ` `, `-`, `+`, atau `\`, jadi keduanya pasti
        // dari git.
        files += usize::from(line.starts_with(b"diff --git "));
        if line.starts_with(b"@@ ") {
            starts.push((offset, offset + line.len()));
        }
        offset += line.len();
    }
    if files != 1 {
        return None;
    }
    let ends = starts
        .iter()
        .skip(1)
        .map(|(start, _)| *start)
        .chain([patch.len()]);
    let parts = starts
        .iter()
        .zip(ends)
        .map(|((start, body), end)| {
            let (old, new) = parse_header(&patch[*start..*body])?;
            Some(Part {
                old,
                new,
                body: &patch[*body..end],
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let header = starts.first().map_or(patch.len(), |(start, _)| *start);
    Some((&patch[..header], parts))
}

/// `@@ -<awal>[,<jumlah>] +<awal>[,<jumlah>] @@ <judul>`
fn parse_header(line: &[u8]) -> Option<(Span, Span)> {
    let line = String::from_utf8_lossy(line);
    let mut words = line.split(' ').skip(1);
    let mut span = |sign: char| {
        let word = words.next()?.strip_prefix(sign)?;
        let (start, count) = word.split_once(',').unwrap_or((word, "1"));
        Some(Span {
            start: start.parse().ok()?,
            count: count.parse().ok()?,
        })
    };
    Some((span('-')?, span('+')?))
}

/// Patch yang hanya berisi `hunk`, siap untuk `git apply`. `None` bila bagian
/// itu tidak ada lagi di `patch`.
fn isolate(patch: &[u8], hunk: &Hunk, reverse: bool) -> Option<Vec<u8>> {
    let (header, parts) = split(patch)?;
    // Nomor baris di sisi yang sedang diubah ikut bergeser setiap kali bagian
    // lain diterapkan, sedangkan di sisi satunya tetap. Yang tetap inilah
    // pengenalnya, supaya dua bagian bisa diklik berturut-turut.
    let part = parts.iter().find(|part| {
        let (fixed, wanted) = if reverse {
            (part.old, hunk.old)
        } else {
            (part.new, hunk.new)
        };
        fixed == wanted && String::from_utf8_lossy(part.body) == hunk.text
    })?;
    encode(header, part, reverse)
}

fn encode(header: &[u8], part: &Part<'_>, reverse: bool) -> Option<Vec<u8>> {
    // Git mencari tempatnya mulai dari nomor baris di sisi hasil, dan nomor
    // itu sudah memperhitungkan bagian lain yang di sini tidak ikut. Bila
    // isinya berulang, bagian ini akan masuk ke tempat yang salah tanpa galat.
    // Jadi kedua sisi diberi nomor baris tempat bagian itu berada sekarang.
    let place = if reverse { part.new } else { part.old };
    let start = if place.count == 0 {
        place.start + 1
    } else {
        place.start
    };
    let name = header
        .split_inclusive(|byte| *byte == b'\n')
        .find_map(|line| line.strip_prefix(b"+++ "))?;
    // Untuk rename, kedua sisi memakai nama baru: yang dipilih hanya isinya.
    let old_name = if let Some(quoted) = name.strip_prefix(b"\"b/") {
        [b"\"a/", quoted].concat()
    } else {
        [b"a/", name.strip_prefix(b"b/")?].concat()
    };
    // Git menambahkan tab di belakang nama yang mengandung spasi, tetapi tidak
    // di baris `diff --git`.
    let bare = |name: &[u8]| {
        let name = name.strip_suffix(b"\n").unwrap_or(name);
        name.strip_suffix(b"\t").unwrap_or(name).to_vec()
    };
    let mut isolated = Vec::with_capacity(header.len() + part.body.len() + 64);
    for piece in [
        b"diff --git ",
        &bare(&old_name)[..],
        b" ",
        &bare(name),
        b"\n--- ",
        &old_name,
        b"+++ ",
        name,
        format!(
            "@@ -{start},{} +{start},{} @@\n",
            part.old.count, part.new.count
        )
        .as_bytes(),
        part.body,
    ] {
        isolated.extend_from_slice(piece);
    }
    Some(isolated)
}
