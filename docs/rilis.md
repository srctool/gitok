# Prosedur rilis

Tag rilis baru mewajibkan Developer ID dan notarization untuk macOS.
Build Dev dan verifikasi paket di `main` memakai tanda tangan ad hoc.
Konfigurasi tag perlu diuji dengan kredensial Apple dan Mac bersih sebelum
menyatakan paket siap didistribusikan.
Paket Windows dan Linux belum ditandatangani, sehingga SmartScreen dan sebagian
distribusi juga akan memperingatkan.

Setiap paket dibuat di OS-nya sendiri. [Workflow rilis](../.github/workflows/release.yml)
menggunakan tag sebagai sumber versi. Tag tetap menunjuk commit asli.

## Verifikasi paket tanpa publikasi

Jalankan `gh workflow run release.yml --ref main` untuk menguji sepuluh
paket dari commit terbaru di main dengan versi yang ada di repo. Periksa
langkah Package pada ketiga OS di GitHub Actions. Jalur main melewati
penerapan versi tag, unggahan artefak, publikasi dan sinkronisasi versi.
Untuk mengulang satu OS di main, tambahkan `-f platform=linux`,
`-f platform=windows` atau `-f platform=macos`. Tag selalu membangun semua OS.
Pengemasan memerlukan Python 3, Cargo dan Git untuk memeriksa
[inventaris lisensi](licenses/README.md).

## Penandatanganan macOS untuk tag

Sebelum membuat tag, siapkan GitHub Actions Secrets berikut pada repo.
Gunakan runner macOS sementara. Jangan memasukkan sertifikat, password
atau berkas kunci privat ke repo, log maupun artefak.

| Secret | Isi |
| --- | --- |
| `MACOS_CERTIFICATE_BASE64` | Ekspor PKCS#12 (.p12) sertifikat Developer ID Application beserta kunci privat dalam Base64 |
| `MACOS_CERTIFICATE_PASSWORD` | Password ekspor .p12 |
| `APPLE_TEAM_ID` | Team ID pemilik sertifikat |
| `APPLE_API_KEY_BASE64` | Kunci privat .p8 untuk team API key App Store Connect dalam Base64 |
| `APPLE_KEY_ID` | Key ID pasangan .p8 |
| `APPLE_ISSUER_ID` | Issuer ID team API key |

Build universal berjalan sebelum langkah yang menerima secrets.
[Skrip penandatanganan](../scripts/sign-macos.py) memilih tepat satu
Developer ID Application sesuai tim di keychain sementara. Skrip menandatangani
aplikasi dengan Hardened Runtime dan stempel waktu, mengirim ZIP sementara
lewat `notarytool`, menunggu status `Accepted`, lalu menempelkan dan
memeriksa tiket aplikasi. DMG berisi aplikasi tersebut juga ditandatangani,
dikirim dan diberi tiket. Keychain sementara dihapus saat langkah berakhir.

Langkah berikutnya membuat ZIP akhir, memeriksa DMG, mengekstrak ZIP
dan memasang DMG baca saja. Tanda tangan, tiket dan penilaian Gatekeeper
harus lulus untuk DMG dan kedua salinan aplikasi. Kegagalan menghentikan
alur sebelum publikasi. Jangan mengganti paket gagal dengan paket ad hoc.

Jalankan `python3 -m unittest discover -s scripts -p 'test_sign_macos.py'`
untuk memeriksa urutan, penolakan dan pembersihan tanpa menghubungi Apple.
Saat memverifikasi rilis nyata, unduh ZIP dan DMG melalui Safari di Mac
bersih, pasang masing-masing secara terpisah, lalu buka dari Finder
tanpa menghapus atribut karantina. Catat versi macOS, arsitektur, nomor
rilis dan hasil tiap peluncuran. Ikuti [panduan Apple](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow)
dan [pengaturan sertifikat runner GitHub](https://docs.github.com/en/actions/how-tos/deploy/deploy-to-third-party-platforms/sign-xcode-applications).

## Prasyarat pengguna dan alat rilis

Pengguna mengikuti [panduan instalasi](instalasi.md). Git CLI diperlukan
untuk bekerja dengan repo. GitHub CLI hanya diperlukan untuk membaca
data panel GitHub. Perintah `gh` di workflow rilis berjalan di runner
untuk memeriksa CI, menerbitkan aset dan mengajukan perubahan versi.

Untuk setiap format paket, uji pada sistem yang memiliki Git tanpa `gh`.
Pastikan peluncuran, commit dan push ke remote lokal berhasil. Buka
panel GitHub dan pastikan panduan instalasi hanya muncul di sana.
Ulangi setelah memasang `gh` tanpa menutup aplikasi.

## Langkah

1. Gunakan [Semantic Versioning](https://semver.org/lang/id/). Perbarui
   `CHANGELOG.md`, gabungkan perubahan ke `main`, lalu tunggu CI untuk
   commit itu lulus.
2. Buat dan push tag `vX.Y.Z` pada commit tersebut. Misalnya, setelah
   memastikan HEAD sesuai dengan commit yang diuji, jalankan
   `git tag v0.6.0` lalu `git push origin v0.6.0`.
3. Workflow menyamakan versi di `Cargo.toml` dan `Cargo.lock` pada salinan
   build macOS, Windows, dan Linux. Setelah sepuluh paket siap, workflow
   menerbitkan rilis. Jika gagal, jalankan ulang dari halaman Actions.
   Penanda berbasis tag pada instalasi manual bisa muncul sebelum paket
   tersedia. Update langsung menunggu aset rilis yang cocok beserta digest.
4. Tinjau dan gabungkan PR sinkronisasi versi ke `main`. Aktifkan
   **Allow GitHub Actions to create and approve pull requests** di pengaturan
   Actions repo agar bot dapat membuka PR. Workflow tidak menggabungkannya.
5. Pastikan **Update** menawarkan paket versi yang benar. Pada instalasi
   terkelola, periksa tautan **Update available** ke halaman rilis.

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

Lihat [update dan rollback](instalasi.md#update-dan-rollback) untuk pilihan
paket. Installer Windows, DMG, DEB, RPM dan Flatpak tidak digunakan sebagai
arsip pengganti. Update langsung memakai ZIP, tar.gz atau AppImage. Pada
Windows portable, folder `data` serta penanda `portable` tetap di tempat.

Setiap runner menguji pemilihan, transfer, verifikasi dan pemulihan paket lokal
melalui tes `built_package_verifies_and_rolls_back`. Tes menyimulasikan respons metadata dan transfer dari berkas yang dibuat
runner. Kode updater memeriksa ukuran dan SHA-256, mengekstrak paket,
memeriksa versi dengan `--version` dan menyimulasikan kegagalan pembukaan
jendela baru. Jalankan hanya dengan build tepercaya. Contoh macOS berikut
memerlukan versi arsip yang sama dengan versi workspace.

```sh
GITOK_TEST_ARCHIVE=dist/Gitok-0.2.1-macos-universal.zip cargo test --locked -p gitok-core --lib update::install::tests::built_package_verifies_and_rolls_back -- --ignored --exact
```

Verifikasi manual di `main` juga menjalankan `packaged_window_does_not_require_gh`
pada ZIP macOS, kedua ZIP Windows, dan tar.gz Linux. Tes membuka dua
jendela pada instalasi production sementara. PATH pertama menyediakan
Git tanpa GitHub CLI. PATH kedua menambahkan `gh` tiruan yang menandai
setiap pemanggilan. Kedua proses harus melaporkan jendela tergambar
dan keluar tanpa memanggil `gh`. Tes ini hanya mencakup startup. Untuk
menguji pemulihan setelah instalasi Git dan pemuatan repo, gunakan
[matriks GUI Dev](pengembangan.md).

Jalankan dari sesi grafis menggunakan paket tepercaya untuk OS yang
sedang dipakai. Linux CI memakai Xvfb dan driver Vulkan perangkat lunak.

```sh
GITOK_TEST_ARCHIVE=dist/Gitok-0.2.1-macos-universal.zip cargo test --locked -p gitok-core --lib update::install::tests::packaged_window_does_not_require_gh -- --ignored --exact
```

Skrip berhenti dengan galat bila kanal atau nomor versi di dalam paket tidak
cocok. Di macOS, tanda tangan juga diperiksa. Di Windows, yang diperiksa juga
nama produk dan bahwa programnya aplikasi GUI. Buka paketnya di folder lain,
jalankan aplikasinya, lalu coba buka repo, stage, dan commit.

Installer Windows dibuat dengan Inno Setup 6. Paket Linux membutuhkan `rpm`, `rpm2cpio`, `cpio`, ImageMagick,
`flatpak`, `flatpak-builder`, `elfutils`, dan `dbus`.

## Ikon dan kapasitas DMG macOS

`GITOK_DIST_DIR=target/paket-macos ./scripts/package-macos.sh` membuat paket
uji terpisah dari `dist`. Skrip membuat volume HFS+ sesuai ukuran logis
aplikasi dan ikon, dengan tambahan 64 MiB untuk metadata dan ruang kerja.
Setelah kompresi, skrip memasang DMG dalam mode baca saja dan membandingkan
`.VolumeIcon.icns` dengan `Gitok.app/Contents/Resources/icon.icns`. Keduanya
harus identik dengan ikon production. Skrip juga memeriksa atribut ikon
Finder dan isi resource `icns` pada berkas DMG lokal.

Ikon volume berada di dalam image. Ikon berkas DMG lokal memakai resource
fork dan atribut Finder yang dapat hilang ketika hanya isi berkas dikirim.
Salinan byte biasa menghasilkan DMG dengan ikon volume yang benar,
tetapi tanpa ikon berkas khusus. Uji unduhan rilis di Finder sebelum
menyatakan kedua ikon terlihat. Bila ikon berkas harus dipertahankan
selama transfer, uji pembungkus ZIP terpisah dengan `ditto -c -k --sequesterRsrc --keepParent`.
ZIP aplikasi yang sudah ada tetap dipakai untuk updater.

## Uji rollback

Untuk menguji jalur HTTPS secara terpisah, gunakan tes berikut. Tes ini
membaca metadata dan mengunduh ZIP macOS Gitok v0.2.0 dari GitHub ke
folder sementara. Digest harus sesuai dengan metadata dan nilai acuan
yang dicatat dalam tes. Tes tidak mengeksekusi arsip unduhan.

```sh
cargo test --locked -p gitok-core --lib update::download::tests::github_release_matches_recorded_digest -- --ignored --exact
```

Di macOS, uji juga pembukaan bundle hasil penggantian lewat LaunchServices.
Tes ini membuka jendela dengan HOME dan repo sementara, menunggu tampilan
digambar lalu keluar. Jalankan dari sesi grafis dengan ZIP lokal tepercaya.

```sh
GITOK_TEST_ARCHIVE=dist/Gitok-0.2.1-macos-universal.zip cargo test --locked -p gitok-core --lib update::install::tests::updated_bundle_opens_and_draws_in_an_isolated_home -- --ignored --exact
```

Untuk menjalankan simulasi di ketiga runner, gunakan
`gh workflow run release.yml --ref main -f rollback=true`. Setelah paket
pertama lulus, runner menambah nomor patch hanya di checkout sementara
dan membuat paket kedua dari kode yang sama. Simulasi memeriksa
penggantian berkas, tanpa menguji migrasi skema antarversi.
Tidak ada tag, artefak unggahan atau rilis dari jalur main.

Untuk dua versi berbeda gunakan build lokal tepercaya di OS yang sesuai.
Skrip mengeksekusi kedua program dengan `--version` di direktori sementara.

```sh
python3 scripts/check-rollback.py dist/Gitok-0.2.0-macos-universal.zip dist/Gitok-0.2.1-macos-universal.zip
```

Gunakan dua arsip tar.gz di Linux atau dua ZIP x64 di Windows.
Tambahkan `--portable` untuk dua ZIP portable. Uji ini mencakup arsip
terpotong, kegagalan penggantian, pemasangan versi baru dan pemulihan versi
lama sambil membandingkan settings.json dan settings.json.bak.

Di runner Windows, [tes Inno Setup](../scripts/ci-windows-rollback.ps1)
juga memasang versi lama, mencoba tujuan yang tidak valid, lalu memasang
versi baru dan versi lama di lokasi yang sama. Tes memeriksa versi produk
dan hash pengaturan sampai proses uninstall selesai. Uji pemulihan khusus
manajer paket Linux masih terpisah dari simulasi arsip.

## Bila rilis bermasalah

Jangan mengganti isi versi yang sudah terbit. Orang yang sudah mengunduhnya tidak
akan tahu bahwa paketnya berbeda.

- **Belum sempat diunduh orang.** Hapus rilis dan tag-nya di GitHub. Penanda update
  hilang saat Gitok mengecek lagi, paling lambat sehari kemudian atau setelah
  aplikasi dibuka ulang.
- **Rilis terbit tanpa paket, dan tag-nya sudah benar.** Jalankan ulang workflow
  rilis. Ia mengunggah kesepuluh paket ke rilis yang sama.
- **Sudah beredar.** Tulis peringatan di halaman rilisnya, perbaiki, lalu terbitkan
  versi berikutnya, misalnya `v0.2.1` setelah `v0.2.0`.
- **Perbaikannya lama.** Kembalikan kode ke versi yang baik terakhir, lalu
  terbitkan sebagai versi baru. Gitok tidak pernah menawarkan versi yang lebih
  rendah.
