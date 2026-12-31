# Inventaris lisensi Gitok

[Gitok](../../LICENSE) memakai Apache-2.0. [Inventaris Cargo](cargo.csv)
mencatat 488 pasangan nama dan versi dari 458 nama crate pihak ketiga.
Angka 1 menandai dependensi normal yang terjangkau pada target tersebut.
Satu versi dapat dipakai di beberapa target.

| Target rilis | Pasangan nama dan versi |
| --- | ---: |
| macOS Apple silicon | 324 |
| macOS Intel | 326 |
| Windows x64 | 302 |
| Linux x86-64 | 428 |

## Memperbarui inventaris

Jalankan dari akar repositori dengan Python 3.9 atau lebih baru dan Cargo.
Perintah pertama menulis ulang cargo.csv, review.csv dan salinan lisensi
Lucide. Perintah kedua juga memeriksa bukti dari repositori asal tanpa
mengubah berkas. Pemeriksaan ID blob memerlukan Git.

```sh
python3 scripts/license-inventory.py
python3 scripts/license-inventory.py --check
```

[Skrip](../../scripts/license-inventory.py) membaca metadata sesuai
[Cargo.lock](../../Cargo.lock). Cargo dapat mengunduh sumber dependensi
target lain pada pemakaian pertama. Untuk setiap target, skrip menelusuri
`gitok-app` dengan fitur `production` melalui `cargo tree`. Dependensi khusus
tes, build, proc-macro dan anggota workspace dikecualikan. Hasil ini masih
perlu dibandingkan dengan isi biner, kode hasil generator dan pustaka native.

Kolom `declared_license` mempertahankan ekspresi dari manifest Cargo.
`root_license_files` hanya berisi nama berkas langsung di akar crate dengan
awalan LICENSE, LICENCE, COPYING, NOTICE atau COPYRIGHT. Ada 44 baris kosong
pada kolom ini. Seluruhnya memiliki deklarasi lisensi di manifest. Periksa
sumber untuk mencari teks dan atribusi yang belum tercakup. Tinjau juga
`option-ext` (MPL-2.0), `encoding_rs` dan `unicode-ident` (ekspresi AND).
Inventaris ini belum memuat kumpulan lengkap pemberitahuan pihak ketiga.

## Pelacakan sumber

[Daftar pemeriksaan](review.csv) memetakan 44 entri tanpa berkas lisensi
di akar crate ke 14 repositori dari metadata Cargo. Kolom revision dan
path_in_vcs berasal dari `.cargo_vcs_info.json` dalam paket. Gunakan
[daftar bukti](sources.csv) untuk mencocokkan versi crate dengan berkas
dalam [upstream](upstream/). Nama subfolder mengikuti nama repositori.
Beberapa versi berbagi salinan jika isi berkas sama.

| Status | Entri | Hasil pemeriksaan |
| --- | ---: | --- |
| source-file | 22 | Manifest cocok dengan revisi asal. Berkas lisensi tersedia di akar repositori. |
| summary | 19 | [Penjelasan objc2](upstream/objc2/LICENSE.md) mencantumkan pilihan lisensi, tautan dan catatan Apple SDK. Periksa atribusi per crate sebelum membuat pemberitahuan. |
| no-root-file | 1 | mac 0.1.1 menyebut MIT/Apache-2.0 di manifest dan README. Draf menyertakan teks standar Apache-2.0 dari LICENSE Gitok. |
| matched-source | 1 | Revisi metadata pathfinder_geometry 0.5.1 tidak ditemukan. Manifest dan [sembilan berkas Rust](pathfinder_geometry-0.5.1.json) cocok dengan [direktori geometry pada commit rilis](https://github.com/servo/pathfinder/tree/1cd5966d3d7c3d395b6886d1ed63eb7b306f9be3/geometry). Kolom revision di sources.csv mencatat commit pembanding. |
| upstream-fix | 1 | Untuk seahash 4.1.0, manifest cocok pada revisi paket. [Teks MIT](upstream/seahash/LICENSE) berasal dari [commit berikutnya yang menambahkan lisensi](https://gitlab.redox-os.org/redox-os/seahash/-/commit/3088c5c912b70b586d27bf553fbe964e025a2c89). |

Untuk memperbarui bukti, periksa revisi di repositori asal dan cocokkan
Cargo.toml pada path_in_vcs dengan Cargo.toml.orig di paket. Periksa juga
berkas di direktori induk dan catatan dalam kode. Simpan salinan asli tanpa
mengubah spasi atau akhir baris. Catat ID blob Git manifest serta setiap
pasangan `nama@ID` di sources.csv. Gunakan titik koma untuk memisahkan
beberapa berkas. Perbarui status dan jumlah di tabel lalu jalankan
`--check`. Pemeriksaan lokal membandingkan dengan bukti yang dicatat,
tanpa mengambil ulang revisi atau menilai kelengkapan atribusi.

- Untuk mac 0.1.1 yang tidak memiliki metadata revisi, seluruh 12 berkas
  sumber dan konfigurasi di [commit rilis](https://github.com/reem/rust-mac/tree/66afc663b68a65633ea165c742b5a9c6734581c2)
  cocok dengan paket, termasuk Cargo.toml yang belum dinormalisasi.
- Empat entri objc2 lama memakai [LICENSE.txt](upstream/objc2/LICENSE.txt).
  Jangan memperluas atribusinya ke revisi yang hanya menyediakan LICENSE.md.
- Periksa [LICENSE.chromium](upstream/accesskit/LICENSE.chromium) bersama
  sumber AccessKit. Header common/src/lib.rs merujuk pada Chromium,
  geometry.rs menyebut kurbo dan executor.rs di accesskit_unix menyebut zbus.
  Pertahankan pemberitahuan dalam kode saat menyusun berkas distribusi.

## Draf pemberitahuan pihak ketiga

Jalankan dari akar repositori setelah memperbarui bukti sumber.

```sh
python3 scripts/test_license_inventory.py
python3 scripts/license-inventory.py --draft-notices
```

Perintah kedua memeriksa inventaris dan bukti sebelum menulis
`target/THIRD-PARTY-NOTICES.draft.txt`. Gunakan berkas ini untuk peninjauan
internal. Paket memakai versi distribusi yang dijelaskan di bawah. Indeks mencakup gabungan empat
target. Setiap nama berkas mengacu ke nomor teks di bagian bawah.
Hanya isi yang identik per byte yang berbagi nomor.

Pada tahap 7 terdapat 875 rujukan berkas dan 70 rujukan header kode
AccessKit serta Pathfinder, dengan 324 teks unik. Generator mengambil
blok komentar awal yang memuat baris hak cipta. Pemeriksaan ini belum
mencakup komentar di tengah berkas atau atribusi kode dependensi lain.

### Atribusi objc2

[Perbaikan upstream](https://github.com/madsmtm/objc2/commit/ee9a7ada2131f5944b8750428e265c15632f2a19)
menambahkan teks lengkap setelah revisi yang dikunci Gitok. Draf mencatat
sumber itu secara terpisah dari LICENSE.md yang ada pada revisi paket.
Untuk 15 entri yang menawarkan Zlib, Apache-2.0 atau MIT, generator memakai
[teks Apache upstream](upstream/objc2/LICENSE-APACHE.txt). Daftar pasangan
nama dan versi bersifat eksplisit agar crate baru tidak otomatis ikut.

Empat entri bertanda `REVIEW:` hanya mendeklarasikan MIT, yaitu block2 0.6.2,
objc2 0.6.5, objc2-encode 4.1.0 dan objc2-foundation 0.3.2. Draf menampilkan
[teks MIT tambahan](upstream/objc2/LICENSE-MIT.txt) dan menyimpan
[pemberitahuan historis](upstream/objc2/LICENSE.txt) secara terpisah.
Berkas historis berasal dari sebelum [perubahan ini](https://github.com/madsmtm/objc2/commit/cfb199226661ec6e4939fcd7cd7531b3c5453076).
[Pengelola belum memastikan kelengkapan atribusi kontributor lain](https://github.com/madsmtm/objc2/issues/826#issuecomment-6107377999).
Penelusuran [riwayat kontribusi](https://github.com/madsmtm/objc2/issues/23)
hingga b4167b58, d7d2fa23, 8d214f54 dan 7b1abfd7 menemukan penggabungan
crate lama milik SSheldon. Riwayat nama berkas LICENSE, AUTHORS dan NOTICE
tidak menunjukkan teks tambahan untuk empat revisi tersebut. Namun,
[implementasi ns_string!](https://github.com/madsmtm/objc2/commit/e8d38d54bf083a96cbc930381be8f9527b5a8f5d)
mengambil kode dari [fruity](https://github.com/nvzqz/fruity/tree/868fd65739c183535a113b54058f994f2ca41736).
Generator menyertakan kredit dan [kedua lisensi](upstream/fruity).
Konfirmasi kelengkapan atribusi masih terbuka.

### Ikon dan data sintaks

Draf memisahkan [pemberitahuan Apache-2.0](upstream/gpui-kit/LICENSE-APACHE)
untuk kode gpui-kit-assets 1.1.0 dari teks lisensi ikonnya. Manifest dan
kedua berkas cocok dengan [revisi GPUI Kit](https://github.com/longbridge/gpui-kit/tree/69b14e8f8481e4e675b179c38dfff33e29b304f5).
Di gpui-component 1.1.0, `src/highlighter/syntect_backend.rs` memanggil
`two_face::syntax::extra_newlines`. Keempat target menggunakan fitur
`syntect-fancy` dari two-face 0.4.5. Pemeriksaan membandingkan ID blob
manifest, koleksi sintaks dan data atribusi dengan [revisi sumber](https://github.com/CosmicHorrorDev/two-face/tree/4f766bcb4499f6340e8d6dd715ab64f52c6e8ca4).
Perubahan versi atau fitur memerlukan pemeriksaan ulang.

[Salinan atribusi sintaks](upstream/two-face/SYNTAXES.md) mencakup pengantar
dan 63 bagian sintaks dari [berkas asli](https://github.com/CosmicHorrorDev/two-face/blob/4f766bcb4499f6340e8d6dd715ab64f52c6e8ca4/generated/acknowledgements_full.md)
dengan ID blob `cb7d096c545ba60495476ef76d30f129a8342648`. Untuk membuatnya
ulang, ambil teks sebelum baris `# Themes`, normalkan akhir baris ke LF,
hapus spasi dan tab di ujung baris, lalu akhiri dengan satu LF. Tema
two-face tidak dipanggil oleh jalur penyorotan ini. Periksa kembali aset
di biner akhir sebelum distribusi.

## Aset

| Komponen | Bukti dan tindak lanjut |
| --- | --- |
| Ikon aplikasi | Sejak [c781a9e](https://github.com/srctool/gitok/commit/c781a9ef2cca0095b37c22d89147df3ab29724c5), kedua SVG menyematkan PNG yang identik dengan [icon.png](../../assets/icon.png). File icon-dev.png berbeda. ICNS dan ICO juga diperbarui pada commit itu. Riwayat ini belum mengidentifikasi pembuat desain. Paket Linux memakai salinan 512×512. |
| Lucide dan Feather | [main.rs](../../crates/gitok-app/src/main.rs) memasang AllAssets dari gpui-kit-assets 1.1.0. Katalog native berisi 1.830 SVG. [LICENSE-LUCIDE](LICENSE-LUCIDE) disalin utuh dari crate, termasuk ISC Lucide dan MIT untuk ikon turunan Feather. |
| Font | Repositori tidak melacak berkas TTF, TTC, OTF atau WOFF. [Komponen](../../crates/gitok-app/src/components.rs) memakai keluarga font tema. Periksa juga biner akhir. Berkas font pengujian dalam sumber dependensi belum membuktikan font itu dikirim. |
| Tema dan sintaks | [Tema Gitok](../../crates/gitok-app/themes/gitok.json) ditanam oleh [theme.rs](../../crates/gitok-app/src/theme.rs). Jalur penyorotan memakai syntect 5.3.0 dan koleksi two-face di atas. |
| Metadata Linux | [AppStream](../../packaging/linux/local.gitok.metainfo.xml) menyebut MIT untuk metadata dan Apache-2.0 untuk proyek. |

## Pemeriksaan distribusi

Pengemasan menjalankan `python3 scripts/license-inventory.py --package-notices DIR --binary BIN`
untuk memeriksa inventaris dan menulis LICENSE serta THIRD-PARTY-NOTICES.txt.
Versi distribusi mempertahankan sumber dan atribusi empat entri objc2.
Penanda internal REVIEW hanya muncul dalam draf. Entri tinjauan yang tidak
dikenal menghentikan pengemasan. Pencarian font hanya mendeteksi salinan
utuh, sehingga font yang dikompresi atau diubah bisa luput.

| Paket | Lokasi dan cara memeriksa |
| --- | --- |
| macOS ZIP dan DMG | [build-app.sh](../../build-app.sh) menyalin kedua berkas ke Contents/Resources sebelum penandatanganan. [Skrip macOS](../../scripts/package-macos.sh) membandingkan hasil ekstraksi ZIP dan volume DMG dengan sumbernya. |
| Windows ZIP, ZIP portable dan setup EXE | [Skrip Windows](../../scripts/package-windows.ps1) membandingkan hash di samping executable setelah ekstraksi dan instalasi. |
| Linux tar.gz, DEB dan RPM | [Skrip Linux](../../scripts/package-linux.sh) membandingkan isi direktori utama tar, /usr/share/doc/gitok pada DEB dan /usr/share/licenses/gitok pada RPM setelah ekstraksi. |
| Linux AppImage | Setelah ekstraksi, periksa /usr/share/licenses/gitok termasuk LIBRARIES.txt dari [pustaka yang disalin](../../scripts/appimage_libraries.py) dan direktori type2-runtime dari [runtime](https://github.com/AppImage/type2-runtime/tree/fedfad51acc2860b2916a1eef32ba4a500ff31ef). Cocokkan kembali lisensi saat mengganti checksum runtime. |
| Linux Flatpak | [Manifest](../../packaging/linux/local.gitok.yml) memasang berkas di /app/share/licenses/gitok. Skrip Linux membandingkan berkas setelah instalasi bundle. |

Pada 29 Desember 2026 paket lokal macOS universal 0.2.1 lulus pemeriksaan
ZIP, DMG dan tanda tangan ad hoc. Tidak ditemukan salinan utuh dari 14
berkas font dependensi. [Verifikasi GitHub Actions](https://github.com/srctool/gitok/actions/runs/52522557556)
pada 6d3c6c3 lulus untuk dua paket macOS dan tiga paket Windows. Ekspor
Flatpak menolak ikon 1024×1024. Setelah perbaikan ukuran ikon menjadi
512×512, [kelima paket Linux](https://github.com/srctool/gitok/actions/runs/52528640791)
lulus pada 39218e1. Tidak ada paket yang diterbitkan oleh kedua pengujian.
Lihat [prosedur verifikasi lintas OS](../rilis.md) untuk menguji semua paket.

## Pustaka statis AppImage

[Daftar sumber](upstream/type2-runtime/SOURCES.txt) mencatat revisi runtime
dan enam pustaka statis. [Skrip build](https://github.com/AppImage/type2-runtime/blob/fedfad51acc2860b2916a1eef32ba4a500ff31ef/scripts/common/install-dependencies.sh)
menetapkan versi libfuse dan squashfuse. Simbol debug menunjukkan musl 1.2.5.
Biner memuat string versi 1.5.6 dan 1.3.2 serta pesan mimalloc.
[Makefile](https://github.com/AppImage/type2-runtime/blob/fedfad51acc2860b2916a1eef32ba4a500ff31ef/src/runtime/Makefile)
juga menautkan mimalloc. Versi mimalloc diambil dari indeks Alpine 3.21
x86_64, sehingga belum terkonfirmasi langsung dari biner.

AppImage menyertakan tiga arsip di `usr/share/licenses/gitok/runtime-sources`.
[Skrip persiapan](upstream/type2-runtime/prepare-relink.sh) memeriksa
[checksum arsip](upstream/type2-runtime/SOURCES.sha256), membandingkan
pemberitahuan dengan sumber, menerapkan patch libfuse tanpa toleransi
perubahan konteks dan memeriksa hasilnya. Setelah ekstraksi AppImage,
skrip pengemasan membandingkan ketiga arsip dengan berkas asal.

Pada 31 Desember 2026 persiapan lokal di macOS lulus untuk runtime
`fedfad51`, libfuse 3.15.0 dan squashfuse 0.5.2. Saat memperbarui runtime,
periksa ulang semua pin, lisensi dan patch, lalu buat ulang SHA256SUMS.
Ikuti [petunjuk penautan ulang](upstream/type2-runtime/RELINK.md) di
Linux x86-64. Uji dengan libfuse yang dimodifikasi, jalankan salinan
AppImage melalui FUSE dan periksa versi Gitok sebelum publikasi.
Pemeriksaan arsip belum mencakup build ulang dan peluncuran ini.
