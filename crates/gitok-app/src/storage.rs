//! Membaca dan menulis file milik pengguna yang disimpan Gitok, sebagai JSON.

use std::{
    fs,
    io::{self, ErrorKind, Write as _},
    path::Path,
};

use serde::{Serialize, de::DeserializeOwned};

/// File yang belum ada berarti isi bawaannya.
pub(crate) fn read<T: Default + DeserializeOwned>(folder: &Path, name: &str) -> io::Result<T> {
    match fs::read(folder.join(name)) {
        Ok(text) => serde_json::from_slice(&text).map_err(io::Error::from),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(T::default()),
        Err(error) => Err(error),
    }
}

/// Ditulis ke file lain dulu lalu ditukar, supaya tidak pernah setengah jadi.
pub(crate) fn write(folder: &Path, name: &str, content: &impl Serialize) -> io::Result<()> {
    write_atomic(folder, name, |file| {
        serde_json::to_writer_pretty(&mut *file, content)?;
        file.write_all(b"\n")
    })
}

pub(crate) fn write_atomic(
    folder: &Path,
    name: &str,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let file = folder.join(name);
    // Bisa berupa symlink ke kumpulan konfigurasi pengguna.
    let file = fs::canonicalize(&file).unwrap_or(file);
    let mut new = tempfile::NamedTempFile::new_in(file.parent().unwrap_or(folder))?;
    write(new.as_file_mut())?;
    new.persist(file)?;
    Ok(())
}
