# Inventaris lisensi Gitok

[Gitok](../../LICENSE) memakai Apache-2.0. [Inventaris Cargo](cargo.csv)
mencatat 488 pasangan nama dan versi dari 458 nama crate pihak ketiga.
Angka 1 menandai dependensi normal yang terjangkau pada target tersebut.
Satu versi dapat dipakai di beberapa target.

| Target rilis | Pasangan nama dan versi |
| --- | ---: |
| macOS Apple silicon | 323 |
| macOS Intel | 325 |
| Windows x64 | 301 |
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
internal. Paket rilis belum menyertakannya. Indeks mencakup gabungan empat
target. Setiap nama berkas mengacu ke nomor teks di bagian bawah.
Hanya isi yang identik per byte yang berbagi nomor.

Pada tahap 6 terdapat 873 rujukan berkas dan 70 rujukan header kode
AccessKit serta Pathfinder, dengan 323 teks unik. Generator mengambil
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
Telusuri asal kode dari [riwayat kontribusi](https://github.com/madsmtm/objc2/issues/23)
sebelum menutup keempat entri ini.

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
| Ikon aplikasi | [Sumber SVG](../../assets/icon.svg) dan hasil konversi ICNS, ICO serta PNG ada di assets. Periksa asal desain dan atribusi. Varian icon-dev dipakai saat pengembangan. |
| Lucide dan Feather | [main.rs](../../crates/gitok-app/src/main.rs) memasang AllAssets dari gpui-kit-assets 1.1.0. Katalog native berisi 1.830 SVG. [LICENSE-LUCIDE](LICENSE-LUCIDE) disalin utuh dari crate, termasuk ISC Lucide dan MIT untuk ikon turunan Feather. |
| Font | Repositori tidak melacak berkas TTF, TTC, OTF atau WOFF. [Komponen](../../crates/gitok-app/src/components.rs) memakai keluarga font tema. Periksa juga biner akhir. Berkas font pengujian dalam sumber dependensi belum membuktikan font itu dikirim. |
| Tema dan sintaks | [Tema Gitok](../../crates/gitok-app/themes/gitok.json) ditanam oleh [theme.rs](../../crates/gitok-app/src/theme.rs). Jalur penyorotan memakai syntect 5.3.0 dan koleksi two-face di atas. |
| Metadata Linux | [AppStream](../../packaging/linux/local.gitok.metainfo.xml) menyebut MIT untuk metadata dan Apache-2.0 untuk proyek. |

## Pemeriksaan distribusi

[Workflow rilis](../../.github/workflows/release.yml) menghasilkan sepuluh
paket. Pada commit 2847b7a, jalur pengemasan berikut belum menyalin berkas
LICENSE Gitok dan pemberitahuan pihak ketiga secara eksplisit.

| Paket | Sumber | Pemeriksaan berikutnya |
| --- | --- | --- |
| macOS ZIP dan DMG | [build-app.sh](../../build-app.sh), [package-macos.sh](../../scripts/package-macos.sh) | Sertakan teks di Contents/Resources sebelum penandatanganan. Periksa hasil ekstraksi ZIP dan volume DMG. |
| Windows ZIP, ZIP portable dan setup EXE | [package-windows.ps1](../../scripts/package-windows.ps1) | Periksa kedua arsip dan folder hasil instalasi Inno Setup. Ikon ICO ditanam oleh [build.rs](../../crates/gitok-app/build.rs). |
| Linux tar.gz, DEB dan RPM | [package-linux.sh](../../scripts/package-linux.sh) | Periksa direktori tar dan berkas yang terpasang dari DEB serta RPM. |
| Linux AppImage | [package-linux.sh](../../scripts/package-linux.sh) | Catat juga pustaka yang disalin dari hasil ldd ke usr/lib dan runtime AppImage. Periksa hasil ekstraksi. |
| Linux Flatpak | [Manifest](../../packaging/linux/local.gitok.yml) | Periksa isi direktori /app setelah instalasi bundle. |

Pemeriksaan lokal dengan `unzip -Z1` pada ZIP macOS universal 0.1.0 dan
0.2.0 hanya menemukan executable, Info.plist, ikon dan data tanda tangan.
Belum ada verifikasi isi sepuluh artefak rilis terbaru.
