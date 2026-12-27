# Prosedur rilis

Paket macOS ditandatangani secara ad hoc, belum dengan Developer ID dan belum
melalui notarization, sehingga macOS akan memperingatkan orang yang mengunduhnya.
Paket Windows dan Linux belum ditandatangani, sehingga SmartScreen dan sebagian
distribusi juga akan memperingatkan.

Setiap paket dibuat di OS-nya sendiri. Setelah CI di `main` lulus, GitHub Actions
mengemas macOS, Windows, dan Linux, lalu membuat rilisnya.

## Penentuan versi

Gitok memakai [Semantic Versioning](https://semver.org/lang/id/). Selama masih
`0.x`, fitur baru menaikkan angka tengah dan perbaikan menaikkan angka terakhir.

Nomornya hanya ada di satu tempat, yaitu `version` di `[workspace.package]` pada
`Cargo.toml`. Tag selalu berbentuk `vX.Y.Z`.

Gitok yang terpasang menawarkan update begitu tag seperti itu muncul di GitHub.
Tag dengan akhiran, misalnya `v1.0.0-rc.1`, tidak pernah ditawarkan. **Jangan
push tag sendiri.** Biarkan tag dibuat bersama rilisnya, supaya penanda update
tidak membuka halaman kosong.

## Langkah

1. Pastikan semua [pemeriksaan sebelum commit](pengembangan.md#sebelum-commit)
   lulus.
2. Naikkan `version` di `Cargo.toml`, lalu jalankan `cargo check` agar
   `Cargo.lock` ikut berubah.
3. Di `CHANGELOG.md`, ubah **Belum dirilis** menjadi nomor versi dan tanggal, lalu
   buat bagian kosong yang baru.
4. Commit dengan pesan `Rilis vX.Y.Z`.
5. Push commit-nya:

   ```sh
   git push origin main
   ```

   Setelah CI di `main` lulus, [workflow rilis](../.github/workflows/release.yml)
   berjalan. Bila `vX.Y.Z` belum punya kesepuluh paket di bawah, ia membuat
   paket itu, lalu menerbitkan rilis beserta tag-nya. Commit yang tidak
   menaikkan versi tidak membuat rilis baru. Jangan buat rilis dari halaman
   GitHub: tag `vX.Y.Z` harus menunjuk commit yang versinya sama, dan paketnya
   diunggah workflow. Bila rilis sudah terbit tanpa paket, workflow
   mengunggahnya ke rilis yang sama. Bila workflow gagal, jalankan ulang dari
   halaman Actions.
6. Buka Gitok versi sebelumnya dan pastikan penanda update muncul serta mengarah
   ke halaman rilis yang benar.

Paket juga bisa dibuat sendiri, misalnya untuk dicoba sebelum versi dinaikkan:

```sh
./scripts/package-macos.sh
./scripts/package-linux.sh
```

```powershell
powershell -ExecutionPolicy Bypass -File scripts/package-windows.ps1
```

Hasilnya:

- `dist/Gitok-X.Y.Z-macos-universal.zip`
- `dist/Gitok-X.Y.Z-macos-universal.dmg`
- `dist/Gitok-X.Y.Z-windows-x64.zip`
- `dist/Gitok-X.Y.Z-windows-x64-portable.zip`
- `dist/Gitok-X.Y.Z-windows-x64-setup.exe`
- `dist/Gitok-X.Y.Z-linux-x86_64.tar.gz`
- `dist/Gitok-X.Y.Z-linux-x86_64.AppImage`
- `dist/Gitok-X.Y.Z-linux-amd64.deb`
- `dist/Gitok-X.Y.Z-linux-x86_64.rpm`
- `dist/Gitok-X.Y.Z-linux-x86_64.flatpak`

Zip macOS dan zip Windows tanpa installer, serta `.tar.gz` Linux, dipakai untuk
update di dalam aplikasi: unduh, ekstrak, lalu ganti aplikasi di lokasinya.
`.dmg`, installer Windows, AppImage, `.deb`, `.rpm`, dan Flatpak untuk pasang
manual. Paket Windows portable menyimpan pengaturannya di folder `data` di
samping programnya.

Skrip berhenti dengan galat bila kanal atau nomor versi di dalam paket tidak
cocok. Di macOS, tanda tangan juga diperiksa. Di Windows, yang diperiksa juga
nama produk dan bahwa programnya aplikasi GUI. Buka paketnya di folder lain,
jalankan aplikasinya, lalu coba buka repo, stage, dan commit.

Installer Windows dibuat dengan Inno Setup 6. Paket Linux membutuhkan `rpm`,
`flatpak`, `flatpak-builder`, `elfutils`, dan `dbus`.

## Bila rilis bermasalah

Jangan mengganti isi versi yang sudah terbit. Orang yang sudah mengunduhnya tidak
akan tahu bahwa paketnya berbeda.

- **Belum sempat diunduh orang.** Hapus rilis dan tag-nya di GitHub. Penanda update
  hilang saat Gitok mengecek lagi, paling lambat sehari kemudian atau setelah
  aplikasi dibuka ulang. Hapus juga bila tag menunjuk commit yang versi
  `Cargo.toml`-nya berbeda.
- **Rilis terbit tanpa paket, dan tag-nya sudah benar.** Jalankan ulang workflow
  rilis. Ia mengunggah kesepuluh paket ke rilis yang sama.
- **Sudah beredar.** Tulis peringatan di halaman rilisnya, perbaiki, lalu terbitkan
  versi berikutnya, misalnya `v0.2.1` setelah `v0.2.0`.
- **Perbaikannya lama.** Kembalikan kode ke versi yang baik terakhir, lalu
  terbitkan sebagai versi baru. Gitok tidak pernah menawarkan versi yang lebih
  rendah.
