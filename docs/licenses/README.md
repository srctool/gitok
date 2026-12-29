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
Perintah pertama menulis ulang CSV dan salinan lisensi Lucide. Perintah kedua
hanya memeriksa kecocokan berkas dengan hasil yang dibuat ulang.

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
path_in_vcs berasal dari `.cargo_vcs_info.json` dalam paket. Untuk 43 entri,
periksa direktori crate dan induknya pada revisi itu sampai akar repositori.
Untuk `mac` 0.1.1, revisi tidak tercantum. Cocokkan sumber dengan arsip
versi tersebut sebelum mengambil atribusi. Dua berkas bernama `copying.rs`
dalam masing-masing versi objc2-foundation adalah kode Rust.
Daftar ini belum memverifikasi isi atau kepemilikan repositori asal.

## Aset

| Komponen | Bukti dan tindak lanjut |
| --- | --- |
| Ikon aplikasi | [Sumber SVG](../../assets/icon.svg) dan hasil konversi ICNS, ICO serta PNG ada di assets. Periksa asal desain dan atribusi. Varian icon-dev dipakai saat pengembangan. |
| Lucide dan Feather | [main.rs](../../crates/gitok-app/src/main.rs) memasang AllAssets dari gpui-kit-assets 1.1.0. Katalog native berisi 1.830 SVG. [LICENSE-LUCIDE](LICENSE-LUCIDE) disalin utuh dari crate, termasuk ISC Lucide dan MIT untuk ikon turunan Feather. |
| Font | Repositori tidak melacak berkas TTF, TTC, OTF atau WOFF. [Komponen](../../crates/gitok-app/src/components.rs) memakai keluarga font tema. Periksa juga biner akhir. Berkas font pengujian dalam sumber dependensi belum membuktikan font itu dikirim. |
| Tema dan sintaks | [Tema Gitok](../../crates/gitok-app/themes/gitok.json) ditanam oleh [theme.rs](../../crates/gitok-app/src/theme.rs). Periksa data sintaks dan tema bawaan syntect 5.3.0 yang masuk biner. |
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
