# Prosedur rilis

Paket macOS standar memerlukan Developer ID dan notarization. Jika kelima
secret Apple kosong, workflow hanya membuat paket macOS dengan akhiran
`-ad-hoc.zip` dan `-ad-hoc.dmg`. Gitok tidak memilihnya untuk update
otomatis. Gatekeeper dapat menolak aplikasi dari unduhan tersebut.
Build Dev dan verifikasi paket di `main` memakai tanda tangan ad hoc.
Konfigurasi tag perlu diuji dengan kredensial Apple dan Mac bersih sebelum
menyatakan paket siap didistribusikan.
Paket Windows dan Linux belum ditandatangani, sehingga SmartScreen dan sebagian
distribusi juga akan memperingatkan.

Setiap paket dibuat di OS-nya sendiri. [Workflow rilis](../.github/workflows/release.yml)
menggunakan tag sebagai sumber versi. Buat dan push tag seperti biasa.
Setelah publikasi, workflow memperbarui `Cargo.toml` dan `Cargo.lock` di
`main` secara otomatis. Tag tetap menunjuk commit asli, sehingga manifest
pada arsip sumber tag bisa memuat versi sebelum sinkronisasi.

## Verifikasi paket tanpa publikasi

Jalankan `gh workflow run release.yml --ref main` untuk menguji sebelas
berkas distribusi dari commit terbaru di main dengan versi yang ada di repo. Periksa
langkah Package pada ketiga OS di GitHub Actions. Verifikasi biasa di main melewati
penerapan versi tag, unggahan artefak, publikasi dan sinkronisasi versi.
Untuk mengulang satu OS di main, tambahkan `-f platform=linux`,
`-f platform=windows` atau `-f platform=macos`. Pada tag, hanya OS dengan paket yang belum lengkap yang dibangun.
Pengemasan memerlukan Python 3, Cargo dan Git untuk memeriksa
[inventaris lisensi](licenses/README.md).

## Penandatanganan macOS untuk tag

Sebelum membuat tag, siapkan GitHub Actions Secrets berikut pada repo.
Gunakan runner macOS sementara. Jangan memasukkan sertifikat, password
atau berkas kunci privat ke repo, log maupun artefak.

| Secret | Isi |
| --- | --- |
| `DEV_ID_CERTIFICATE` | Ekspor PKCS#12 (.p12) sertifikat Developer ID Application beserta kunci privat dalam Base64 |
| `DEV_ID_CERTIFICATE_PASSWORD` | Password ekspor .p12 |
| `APPLE_ID` | Alamat email akun Apple Developer |
| `APPLE_ID_PASSWORD` | App-specific password baru khusus Gitok |
| `APPLE_TEAM_ID` | Team ID pemilik sertifikat |

Gitok memakai nama secret yang sama dengan Togok. Sertifikat Developer ID
Application yang masih valid bisa dipakai untuk kedua aplikasi dalam tim
yang sama. Metode ini tidak memerlukan API key App Store Connect.

1. Periksa akun di **Xcode → Settings → Apple Accounts**. Cocokkan
   [Team ID](https://developer.apple.com/help/glossary/team-id/) dengan
   **Membership details** di akun Apple Developer.
2. Jika memakai berkas `.p12` yang sama dengan Togok, gunakan password
   ekspor aslinya untuk `DEV_ID_CERTIFICATE_PASSWORD`. Jika lupa password,
   [ekspor ulang](https://support.apple.com/guide/keychain-access/import-and-export-keychain-items-kyca35961/mac)
   sertifikat dan kunci privat dari **My Certificates** di Keychain Access
   ke berkas baru dengan password baru. Biarkan berkas Togok tetap utuh.
3. Buat [app-specific password](https://support.apple.com/en-us/102654)
   berlabel `Gitok` di [akun Apple](https://account.apple.com/) untuk
   `APPLE_ID_PASSWORD`. Jangan gunakan password utama akun Apple.

Pada tag, `Prepare` memilih jalur penandatanganan dari status kelima
secret. Nilainya baru diberikan ke langkah signing macOS setelah build
universal selesai. Jika hanya sebagian secret terisi, job macOS harus
gagal. Workflow tetap menerbitkan paket Windows dan Linux yang lulus.
[Skrip penandatanganan](../scripts/sign-macos.py) memilih tepat satu
Developer ID Application sesuai tim di keychain sementara. `notarytool`
memvalidasi akun dan menyimpan profil `gitok-notary` di keychain yang sama
untuk kedua pengiriman ke Apple. Skrip menandatangani
aplikasi dengan Hardened Runtime dan stempel waktu, mengirim ZIP sementara
lewat `notarytool`, menunggu status `Accepted`, lalu menempelkan dan
memeriksa tiket aplikasi. DMG berisi aplikasi tersebut juga ditandatangani,
dikirim dan diberi tiket. Sebelum penandatanganan, skrip menambahkan
keychain sementara ke daftar pencarian pengguna dan memeriksa bahwa
identitas terlihat oleh codesign. Saat langkah berakhir, skrip memulihkan
daftar semula dan menghapus keychain sementara.

Langkah berikutnya membuat ZIP akhir, memeriksa DMG, mengekstrak ZIP
dan memasang DMG baca saja. Tanda tangan, tiket dan penilaian Gatekeeper
harus lulus untuk DMG dan kedua salinan aplikasi. Kegagalan menghentikan
publikasi macOS. Workflow tidak mengulang build yang gagal dengan tanda
tangan ad hoc.

Jalankan `python3 -m unittest discover -s scripts -p 'test_sign_macos.py'`
untuk memeriksa urutan, penolakan dan pembersihan tanpa menghubungi Apple.
Saat memverifikasi rilis nyata, unduh ZIP dan DMG melalui Safari di Mac
bersih, pasang masing-masing secara terpisah, lalu buka dari Finder
tanpa menghapus atribut karantina. Catat versi macOS, arsitektur, nomor
rilis dan hasil tiap peluncuran. Ikuti [panduan Apple](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow)
dan [pengaturan sertifikat runner GitHub](https://docs.github.com/en/actions/how-tos/deploy/deploy-to-third-party-platforms/sign-xcode-applications).

### Jika muncul `Missing signing secrets`

Buka [Actions secrets Gitok](https://github.com/srctool/gitok/settings/secrets/actions)
dan pilih **New repository secret** untuk setiap nama yang kurang. Job macOS
tidak menggunakan GitHub Environment. Secret yang hanya tersimpan di
environment atau di tab **Variables** tidak terbaca oleh job ini.

Sebagai alternatif, jalankan perintah berikut satu per satu di Terminal
macOS. Sesuaikan lokasi berkas .p12 di luar repo. Empat perintah terakhir
meminta nilai secara interaktif.

```sh
base64 -i "/lokasi/DeveloperID.p12" | gh secret set DEV_ID_CERTIFICATE --repo srctool/gitok
gh secret set DEV_ID_CERTIFICATE_PASSWORD --repo srctool/gitok
gh secret set APPLE_ID --repo srctool/gitok
gh secret set APPLE_ID_PASSWORD --repo srctool/gitok
gh secret set APPLE_TEAM_ID --repo srctool/gitok
```

Periksa nama dengan `gh secret list --repo srctool/gitok`.
Jika tag sudah memakai kelima nama di atas, buka run **Release** dan pilih
**Re-run failed jobs**. Jika artefak job yang berhasil sudah kedaluwarsa
(retensi tiga hari), pilih **Re-run all jobs**.

[Menjalankan ulang workflow](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/re-run-workflows-and-jobs)
tetap memakai commit semula. Untuk tag lama yang meminta API key, seperti
`v0.2.2`, buat tag versi berikutnya setelah perubahan workflow masuk ke
`main` dan CI lulus. Biarkan tag lama menunjuk commit aslinya.

### Melengkapi paket macOS dari tag yang sudah terbit

Jika skrip signing pada tag lama gagal, jalankan perbaikan dari main
setelah meninjau skrip terbaru. Contoh untuk v0.2.4 berikut menerbitkan
hanya ZIP dan DMG bertanda tangan yang belum ada.

```sh
gh workflow run release.yml --ref main -f platform=macos -f repair_macos=v0.2.4
```

Workflow memeriksa rilis publik, asal commit di main dan CI yang lulus
pada SHA tag. Build memakai checkout commit tag dengan skrip signing
terbaru dari main. Mode ini menolak rollback, rilis baru dan paket ad hoc.
Tanpa input `repair_macos`, verifikasi main tetap tidak menerbitkan paket.

Jika GitHub gagal menyediakan runner ARM64 sebelum langkah pertama,
tambahkan `-f macos_runner=macos-15-intel` saat menjalankan ulang perintah
di atas. Kedua jenis runner membangun dan memeriksa aplikasi universal
untuk Apple Silicon dan Intel. Pilihan ini hanya berlaku pada proses manual.

## Prasyarat pengguna dan alat rilis

Pengguna mengikuti [panduan instalasi](instalasi.md). Git CLI diperlukan
untuk bekerja dengan repo. GitHub CLI hanya diperlukan untuk membaca
data panel GitHub. Perintah `gh` di workflow rilis berjalan di runner
untuk memeriksa CI, menerbitkan aset dan menjalankan CI setelah sinkronisasi versi.

Untuk setiap format paket, uji pada sistem yang memiliki Git tanpa `gh`.
Pastikan peluncuran, commit dan push ke remote lokal berhasil. Buka
panel GitHub dan pastikan panduan instalasi hanya muncul di sana.
Ulangi setelah memasang `gh` tanpa menutup aplikasi.

## Pemeriksaan sebelum membuat tag

Dari akar repo dengan GitHub CLI yang sudah masuk dan memiliki akses
membaca metadata Actions, jalankan contoh berikut dengan nomor versi tujuan.

```sh
python3 -B scripts/release-version.py --check v0.2.4
```

Mode `--check` hanya membaca data. Skrip memeriksa manifest dan lock
pada SHA HEAD, kecocokan dengan main GitHub, ketersediaan nama tag
lokal dan remote, serta keberhasilan CI lengkap pada SHA tersebut di
`main` melalui push atau `workflow_dispatch`. CI pull request tidak cukup.
Perubahan lokal yang belum masuk commit tidak ikut diperiksa.
Skrip juga memeriksa keberadaan lima nama secret repo dan memberi
peringatan jika konfigurasi Apple tidak lengkap atau paket macOS hanya
tersedia dalam mode ad hoc. Nilai secret, validitas
sertifikat dan hasil notarization baru diuji oleh job penandatanganan.

Jika CI gagal atau masih berjalan, tunggu hasilnya atau perbaiki
kegagalan sebelum membuat tag. [Release v0.2.3](https://github.com/srctool/gitok/actions/runs/52720280073)
berhenti di Prepare karena CI pada `3640223` belum lulus. CI yang
lulus pada commit berikutnya hanya berlaku untuk SHA baru tersebut.
Jangan memindahkan tag lama.

## Langkah

1. Gunakan [Semantic Versioning](https://semver.org/lang/id/). Perbarui
   `CHANGELOG.md`, gabungkan perubahan ke `main`, lalu tunggu CI untuk
   commit itu lulus.
2. Jalankan pemeriksaan di atas untuk versi tujuan. Buat tag pada SHA
   yang tercetak. Misalnya untuk v0.2.4, isi variabel `sha` dengan
   SHA lengkap yang lulus pemeriksaan, lalu jalankan `git tag v0.2.4 "$sha"`.
   Periksa tujuan tag dengan `git rev-parse v0.2.4^{commit}` sebelum
   menjalankan `git push origin refs/tags/v0.2.4`.
3. Workflow menyamakan versi di `Cargo.toml` dan `Cargo.lock` pada salinan
   build macOS, Windows, dan Linux. Setelah job build selesai, **Publish**
   memeriksa ulang SHA tag dan mengunggah aset tiap OS yang berhasil.
   Bila satu OS gagal, paket OS lain tetap tersedia. Run dapat berstatus
   gagal meskipun beberapa paket sudah terbit. Jika tidak ada build yang
   berhasil, workflow tidak membuat rilis kosong.
   Penanda berbasis tag pada instalasi manual bisa muncul sebelum paket
   tersedia. Update langsung menunggu aset rilis yang cocok beserta digest.
4. **Sync published version to main** memeriksa kembali SHA tag dan
   keberadaan paket publik. Setelah **Publish** berhasil, meski baru sebagian
   OS tersedia, atau saat semua paket sudah terbit pada percobaan sebelumnya,
   job memperbarui versi workspace dan kedua crate di lockfile. Push ke
   `main` hanya memuat dua berkas Cargo. Jika `main` maju selama proses
   ini, job memeriksa ulang versi hingga tiga percobaan. Versi yang lebih
   baru tidak diturunkan. Verifikasi paket serta perbaikan macOS dari
   `main` tidak menjalankan sinkronisasi.
   [Push dengan GITHUB_TOKEN](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow)
   tidak memicu CI push. Job memanggil `ci.yml` melalui `workflow_dispatch`
   dan memerlukan izin `contents: write` serta `actions: write`. Jika pemicu
   CI gagal, ulangi job sinkronisasi. Bila push ditolak sementara `main`
   tetap sama, periksa ringkasan job untuk tautan PR dari branch
   `release/version-vX.Y.Z`. Job melaporkan kegagalan sampai masalah
   ditangani. Workflow tidak mengubah aturan branch atau memaksa push.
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
- `dist/Gitok-X.Y.Z-macos-universal.dmg.zip`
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
pada ZIP macOS, kedua ZIP Windows, tar.gz Linux dan AppImage. AppImage
memakai mode ekstraksi tanpa FUSE, dengan `dirname` dan `readlink` di PATH
untuk AppRun. Di macOS,
`scripts/check-macos-dmg.sh` juga memasang DMG dalam mode baca saja,
menyalin Gitok.app ke folder sementara lalu melepas volume sebelum
memeriksa tanda tangan, versi dan startup.

Pada langkah Package di main, `GITOK_CHECK_PACKAGE_WINDOWS=true` menguji
Gitok.exe setelah instalasi Inno Setup sebelum uninstall. Di Linux,
`installed_window_does_not_require_gh` menguji biner hasil ekstraksi DEB
dan RPM serta biner dari instalasi Flatpak, semuanya langsung di host.
Jalur rollback Linux di bawah menguji instalasi DEB dan RPM dengan
pengelola paket. Flatpak menjalankan `--version` di dalam sandbox.
Di main, [uji sandbox](../scripts/check-flatpak-window.sh) juga membuka
aplikasi terpasang dengan Xvfb dan bus sesi baru. Tes memeriksa akses
ke repo sementara melalui Git di host, lalu menunggu konfirmasi bahwa
jendela tergambar di X11. Folder uji di bawah HOME dapat dibaca dari
kedua lingkungan dan terpisah dari pengaturan pengguna.

Setiap tes biner di host membuka dua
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
sh scripts/check-macos-dmg.sh dist/Gitok-0.2.1-macos-universal.dmg
```

Skrip berhenti dengan galat bila kanal atau nomor versi di dalam paket tidak
cocok. Di macOS, tanda tangan juga diperiksa. Di Windows, yang diperiksa juga
nama produk dan bahwa programnya aplikasi GUI. Buka paketnya di folder lain,
jalankan aplikasinya, lalu coba buka repo, stage, dan commit.

Installer Windows dibuat dengan Inno Setup 6. Paket Linux membutuhkan `rpm`, `rpm2cpio`, `cpio`, ImageMagick,
`flatpak`, `flatpak-builder`, `elfutils`, dan `dbus`.

## Ikon dan kapasitas DMG macOS

Untuk memperbarui ikon dari PNG 1024 × 1024, jalankan
`swift scripts/macos-icons.swift assets` di macOS. Skrip mengompilasi
ICNS production dan Dev pada ukuran 16 sampai 512 poin, masing-masing
dengan skala 1× dan 2×. PNG Linux dan ICO Windows tetap terpisah.
Jika gambar sumber berubah, periksa lagi batas transparan dan garis
production sebelum mengemas. Pada kanvas 256 piksel, sisi gambar
sepanjang 206 piksel menyisakan 25 piksel di setiap tepi.

[Pemeriksaan ICNS](../scripts/check-macos-icons.swift) membaca sepuluh representasi
per kanal tanpa membuka aplikasi atau mengubah ikon. Jalankan dari akar repo.
Perintah kedua memeriksa salinan yang digunakan kedua bundle.

```sh
swift scripts/check-macos-icons.swift
swift scripts/check-macos-icons.swift "/Applications/Gitok.app/Contents/Resources/icon.icns" \
    "Gitok Dev.app/Contents/Resources/icon.icns"
```

Pada macOS 27.2.1 tanggal 31 Desember 2026, ambang alfa 128 memisahkan
bidang ikon dari bayangan tipis. Lebar × tinggi bidang dalam piksel
diambil dari ICNS masing-masing, tanpa pembesaran Dock.

| Kanvas | Gitok 0.2.4 | Gitok Dev 0.2.1 | Calculator | Notes |
| ---: | ---: | ---: | ---: | ---: |
| 16 | 12 × 12 | 12 × 10 | 12 × 12 | 12 × 12 |
| 32 | 26 × 26 | 26 × 24 | 26 × 26 | 26 × 26 |
| 128 | 102 × 102 | 102 × 100 | 102 × 102 | 102 × 102 |
| 256 | 206 × 206 | 206 × 204 | 206 × 206 | 206 × 206 |

Sumber Dev memiliki sedikit ruang transparan tambahan di atas dan bawah.
Skrip memeriksa margin tiap sisi dan menolak keluarga ukuran yang tidak
lengkap, kedua ikon yang sama persis, serta aset tertukar.

Bandingkan dua bundle dengan nama berbeda di jendela Finder yang sama.
Buka keduanya dan periksa di Dock pada ukuran dan pembesaran yang sama.
Gunakan Notes dan Calculator sebagai acuan. Periksa garis hitam, tepi
transparan dan label Dev, terutama pada ukuran kecil.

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
tetapi tanpa ikon berkas khusus. Untuk mempertahankan kedua ikon, unduh
`macos-universal.dmg.zip` dari rilis bertanda tangan dan ekstrak dengan
Archive Utility di macOS. Bandingkan ikon berkas DMG, volume setelah
dipasang dan Gitok.app di Finder. ZIP aplikasi `macos-universal.zip`
tetap dipakai untuk updater. Paket ad hoc dan perbaikan tag lama tetap
memakai dua berkas macOS.

[Skrip pembungkus](../scripts/wrap-macos-dmg.sh) memakai
`ditto -c -k --sequesterRsrc` agar berkas DMG ada langsung di akar ZIP.
Setelah ekstraksi, skrip membandingkan data, resource fork dan isi ikon,
lalu memeriksa flag Finder. Untuk distribusi bertanda tangan, skrip
mengulang pemeriksaan codesign, tiket notarization dan Gatekeeper pada DMG
hasil ekstraksi.

## Penautan ulang AppImage

Untuk ENG-10, [skrip verifikasi](../scripts/check_appimage_relink.py) menguji
[petunjuk penautan ulang](licenses/upstream/type2-runtime/RELINK.md) pada salinan
sementara. Jalankan dari akar proyek. Periksa persiapan secara offline
dengan direktori berisi tiga arsip asli yang tercantum di
[SOURCES.sha256](licenses/upstream/type2-runtime/SOURCES.sha256).

```sh
python3 -B scripts/check_appimage_relink.py --sources-only /path/to/runtime-sources
```

Mode ini memeriksa checksum, pemberitahuan, patch dan penyisipan penanda
pada jalur sukses `fuse_session_mount`. Build dan mount masih perlu diuji.

Untuk pengujian lengkap gunakan Linux x86-64 dengan Docker, FUSE yang
berfungsi, akses paket Alpine dan folder sementara yang mengizinkan
eksekusi. Gunakan **AppImage tepercaya dari checkout yang sama** karena
skrip menjalankan paket itu. Sediakan appimagetool yang dapat dieksekusi
sesuai checksum di [package-linux.sh](../scripts/package-linux.sh).
Ganti nama file dan versi contoh sesuai hasil build.

```sh
python3 -B scripts/check_appimage_relink.py \
  --image /path/to/Gitok.AppImage --tool /path/to/appimagetool --version 0.2.4
```

Skrip menyiapkan sumber yang disertakan di dalam paket, membangun runtime
dengan Docker dan mengemas ulang salinan lokal. Versi Gitok harus sama saat
paket asli dan hasil penautan ulang dijalankan melalui ekstraksi maupun
saat salinan baru dijalankan melalui FUSE. Penanda harus muncul di stderr
hanya pada jalur mount. Skrip menghapus direktori sementara saat selesai.
Image build Docker `type2-runtime-build` dan cache Docker dapat tersisa.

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

Untuk menguji rilis publik terbaru di macOS, siapkan dua ZIP dari GitHub
Releases dan periksa digest serta asalnya lebih dahulu. Pakai jalur absolut.
Tes membaca versi dari bundle lama, memeriksa bahwa versi terbaru tidak
ditawarkan lagi, dan mencocokkan ZIP acuan dengan metadata GitHub sebelum
updater mengunduh sendiri paket terbaru. Gunakan hanya paket tepercaya
karena updater menjalankan `--version`. Tes memeriksa Gatekeeper, memaksa
satu kegagalan restart untuk menguji rollback, lalu memasang hasil unduhan
di folder sementara dan menunggu jendela tampil dengan pengaturan utuh.
Ganti nama ZIP kedua jika sudah ada rilis lebih baru.

```sh
GITOK_TEST_PREVIOUS="$PWD/dist/Gitok-0.2.0-macos-universal.zip" \
GITOK_TEST_ARCHIVE="$PWD/dist/Gitok-0.2.4-macos-universal.zip" \
cargo test --locked -p gitok-core --lib update::install::tests::published_update_downloads_and_restarts_in_an_isolated_home -- --ignored --exact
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
dan hash pengaturan sampai proses uninstall selesai.

### Instalasi dan rollback DEB serta RPM

Untuk menguji Linux saja, jalankan perintah berikut di repo Gitok.

```sh
gh workflow run release.yml --ref main -f platform=linux -f rollback=true
```

Setelah memeriksa kedua arsip, [tes paket Linux](../scripts/ci-linux-rollback.sh)
menjalankan dua container amd64 sementara di runner GitHub. Ubuntu 24.04
memakai APT untuk DEB dan Fedora 44 memakai DNF untuk RPM. Tiap container
menerima dua berkas paket sebagai mount baca saja. Perbarui tag image
beserta digest dalam skrip saat mengganti versi distro.

Image minimal Ubuntu mengecualikan sebagian besar isi `/usr/share/doc`.
Di container uji saja, aturan `dpkg` mengizinkan kembali direktori
`gitok` beserta `LICENSE` dan `THIRD-PARTY-NOTICES.txt` agar pemeriksaan
instalasi desktop tetap mencakup kedua berkas tersebut.

Tes memeriksa versi dan arsitektur di basis data paket, kanal production,
perintah Git, berkas desktop, ikon dan pemberitahuan lisensi. Setelah
upgrade dan downgrade, kedua berkas pengaturan harus tetap identik.
Setelah uninstall, pengaturan harus tetap ada dan program, ikon serta
berkas desktop harus hilang. Peluncuran dari menu desktop dan migrasi
konfigurasi antarversi produk masih perlu diuji pada perangkat acuan.

## Bila rilis bermasalah

Jangan mengganti isi versi yang sudah terbit. Orang yang sudah mengunduhnya tidak
akan tahu bahwa paketnya berbeda.

- **Belum sempat diunduh orang.** Hapus rilis dan tag-nya di GitHub. Penanda update
  hilang saat Gitok mengecek lagi, paling lambat sehari kemudian atau setelah
  aplikasi dibuka ulang.
- **Aset belum lengkap pada tag yang benar.** Jalankan ulang **Release**
  pada tag tersebut. **Re-run all jobs** membaca ulang daftar aset dan
  membangun hanya OS yang belum lengkap. **Publish** mengisi nama yang
  belum ada tanpa menimpa aset lama. Aset kosong atau berstatus selain
  `uploaded` memerlukan pemeriksaan manual. Untuk workflow versi lama,
  ikuti petunjuk tag lama di bagian penandatanganan.
- **Sudah beredar.** Tulis peringatan di halaman rilisnya, perbaiki, lalu terbitkan
  versi berikutnya, misalnya `v0.2.1` setelah `v0.2.0`.
- **Perbaikannya lama.** Kembalikan kode ke versi yang baik terakhir, lalu
  terbitkan sebagai versi baru. Gitok tidak pernah menawarkan versi yang lebih
  rendah.
