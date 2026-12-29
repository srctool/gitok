# Benchmark Gitok Dev

Dari root proyek, jalankan perintah berikut dengan Python 3.9 atau lebih baru, Git, Rust dan sesi desktop aktif. Biarkan jendela Gitok terlihat. Gunakan nama berkas berbeda setiap kali mengulang pengukuran.

```sh
python3 scripts/benchmark.py > hasil.json
```

Gunakan `python3 scripts/benchmark.py --release > hasil-release.json` untuk Gitok Dev teroptimasi. Fitur `production` menonaktifkan skenario GUI ini.

Setiap proses memakai pengaturan baru dan proyek Git sementara dari tes `flows`. Repo induk memiliki dua commit dan lima entri terlacak, termasuk dua submodule. Masing-masing submodule memiliki satu commit dan dua entri. Git berjalan lewat program perantara tes. Pemantauan perubahan eksternal dimatikan selama skenario. Cache sistem operasi tetap dipertahankan.

Untuk merangkum beberapa berkas JSON yang sudah disimpan, gunakan perintah berikut dari root proyek.

```sh
python3 scripts/benchmark.py --summary docs/benchmarks/macos-dev.json docs/benchmarks/macos-dev-2.json docs/benchmarks/macos-dev-3.json
```

Ringkasan memakai satu nilai per proses. Untuk interaksi dan RAM, nilai itu adalah median sampel dalam proses tersebut. Kolom terakhir menghitung proses yang berada di bawah ambang. Skrip menolak penggabungan hasil jika metadata perangkat, versi, commit, profil, kondisi cache, ukuran jendela atau proyek uji berbeda. Bandingkan dua profil dengan membuat ringkasan terpisah.

## Cara membaca hasil

- Startup dihitung sejak peluncuran proses Gitok sampai pengecekan Git dan pembacaan proyek awal selesai serta jendela digambar secara eksplisit. Pemeriksaan kesiapan berjalan setiap 50 ms. Kompilasi dan penyiapan repo berada di luar interval ini.
- Input dihitung sejak pengiriman pintasan palet perintah ke GPUI hingga pemanggilan gambar selesai. Tes memeriksa fokus palet sesudahnya. Ada lima percobaan per proses.
- Perpindahan repo diukur sepuluh kali antara proyek induk dan auth setelah keduanya dibuka. Tes mengukur pemilihan repo hingga gambar pertama selesai, lalu memeriksa repo aktif dan ketersediaan status. Pembacaan lanjutan bisa tetap berjalan.
- Kedua pengukuran interaksi memakai render eksplisit. Waktu antrean input OS dan presentasi frame ke monitor belum terukur.
- `fetch_draws_1s` menghitung render komponen utama selama satu detik saat fetch sengaja diperlambat. Jendela yang tertutup dapat berhenti digambar. Nilai nol tidak memberikan informasi FPS layar.
- Dua detik setelah fetch selesai, aplikasi dibiarkan diam selama sembilan detik. Skrip membaca CPU kumulatif dan memori residen proses Gitok sebanyak empat kali dengan jeda dua detik. CPU dihitung terhadap satu inti. RAM memakai median dalam MB desimal. Di macOS resolusi waktu CPU dari `ps` adalah 0,01 detik, sehingga selisih 0,01 detik setara sekitar 0,17% selama enam detik.

## Hasil awal macOS

Gitok Dev 0.2.1 dengan profil dev (dependensi eksternal memakai opt-level 1), kode dasar `25ad928` dengan tambahan pengukuran ENG-01. Mac15,6, Apple M3 Pro 11 inti, RAM 18 GiB, macOS 27.2.1, Git 2.51.0, Rust 1.101.0. Data mentah tersedia untuk [proses pertama](macos-dev.json), [kedua](macos-dev-2.json) dan [ketiga](macos-dev-3.json).

Ukuran area aplikasi 900 × 540 piksel logis. Angka interaksi dan RAM merupakan median per proses.

| Metrik | Target | 1 | 2 | 3 | Perbandingan awal |
| --- | ---: | ---: | ---: | ---: | --- |
| Startup (detik) | < 1 | 2,035 | 1,418 | 1,447 | Ketiganya di atas target |
| Palet perintah (ms) | < 100 | 9,108 | 8,001 | 7,926 | Render di bawah target |
| Animasi (FPS) | ≥ 60 | — | — | — | Tidak ada render otomatis teramati |
| CPU diam (%) | < 1 | 0,166 | 0,000 | 0,000 | Di bawah target pada resolusi alat |
| RAM diam (MB) | < 150 | 116,66 | 126,21 | 114,70 | Di bawah target |
| Perpindahan repo (ms) | < 100 | 1,450 | 1,556 | 0,772 | Render di bawah target |

Pengukuran ini belum mengesahkan [target performa](../../NEXT.md#target-performa). Ulangi pada perangkat acuan macOS, Linux dan Windows dengan build teroptimasi. Catat model perangkat, memori, skala layar dan refresh rate jika belum tersedia di JSON. Untuk FPS dan latensi visual, gunakan pengukuran waktu presentasi frame di layar dengan jendela terlihat penuh. Verifikasi startup dingin secara terpisah karena cache OS dan program perantara Git dapat memengaruhi hasil.

## Hasil macOS dengan profil release

Gitok Dev 0.2.1 pada commit `c8563a1`, profil Cargo `release` tanpa fitur `production`. Perangkat, proyek, ukuran jendela dan kondisi cache sama seperti pengukuran profil dev. Lihat [proses pertama](macos-release-1.json), [kedua](macos-release-2.json) dan [ketiga](macos-release-3.json).

| Metrik | Target | Minimum | Median | Maksimum | Di bawah ambang |
| --- | ---: | ---: | ---: | ---: | ---: |
| Startup (ms) | < 1000 | 1344,535 | 1720,792 | 2010,481 | 0/3 |
| Render palet (ms) | < 100 | 2,256 | 6,305 | 6,347 | 3/3 |
| Animasi (FPS) | ≥ 60 | — | — | — | Belum terukur |
| CPU diam (%) | < 1 | 0,000 | 0,000 | 0,166 | 3/3 |
| RAM diam (MB) | < 150 | 103,719 | 107,274 | 111,616 | 3/3 |
| Render repo (ms) | < 100 | 0,518 | 0,596 | 0,775 | 3/3 |

Ketiga proses melampaui batas startup satu detik. Median startup profil release mencapai 1,72 detik, dibandingkan 1,45 detik pada profil dev. Rentang pengukuran tumpang tindih. Tiga proses per profil belum cukup untuk menyimpulkan penyebab perbedaan. Pengukuran berikutnya perlu memisahkan waktu membuka jendela, pemeriksaan Git dan pembacaan proyek awal.

Selama fetch, jumlah render otomatis dalam satu detik berturut-turut 0, 126 dan 0. Ketiganya mencatat nol render selama sembilan detik saat diam. Jumlah render komponen belum membuktikan berapa frame yang tampil di layar.

## Rincian startup macOS

Tiga pengukuran baru memakai profil release pada kode dasar `59213c9` dengan pencatatan tahap startup. Konfigurasi lain tetap sama. Data tersedia untuk [proses pertama](macos-stages-1.json), [kedua](macos-stages-2.json) dan [ketiga](macos-stages-3.json).

```sh
python3 scripts/benchmark.py --summary docs/benchmarks/macos-stages-1.json docs/benchmarks/macos-stages-2.json docs/benchmarks/macos-stages-3.json
```

| Tahap startup (ms) | Minimum | Median | Maksimum |
| --- | ---: | ---: | ---: |
| Peluncuran hingga pembuatan jendela | 611,268 | 900,925 | 1152,554 |
| Inisialisasi sebelum pemeriksaan Git | 0,782 | 0,793 | 1,339 |
| Pemeriksaan Git | 214,321 | 282,515 | 368,785 |
| Pembacaan dan pemasangan proyek | 193,379 | 292,935 | 517,042 |
| Menunggu tes mendeteksi keadaan diam | 20,978 | 22,863 | 38,426 |
| Render eksplisit | 0,896 | 0,898 | 0,901 |

Startup total berkisar 1.059–1.839 ms dengan median 1.724 ms. Ketiga proses melampaui target satu detik. Tahap terlama pada setiap proses berlangsung sebelum callback pembuatan jendela. Angka ini mencakup peluncuran proses, inisialisasi aplikasi dan pembuatan jendela oleh GPUI. Waktu presentasi frame pertama di monitor belum diketahui.

Pemeriksaan Git dihitung sejak penjadwalan pemeriksaan sampai pembacaan proyek dimulai. Tahap proyek berakhir ketika aplikasi selesai memasang workspace pertama. Keduanya mencakup waktu penjadwalan dan penggunaan program perantara Git. Sisa waktu hingga tes mendeteksi aplikasi diam dan menggambar ulang diukur terpisah.

Setiap laporan menyimpan durasi dalam mikrodetik di `gui.startup_stages_us`. Jumlah seluruh tahap harus sama dengan `gui.startup_us` untuk setiap proses. Median tiap tahap dapat berasal dari proses yang berbeda. Laporan lama tetap bisa dirangkum secara terpisah.

## Peluncuran sebelum jendela di macOS

Tiga proses profil release memakai kode dasar `3d5737d` dengan pencatatan tambahan di Gitok Dev. Lihat [proses pertama](macos-launch-1.json), [kedua](macos-launch-2.json) dan [ketiga](macos-launch-3.json). Untuk mengulang ringkasan, jalankan perintah berikut dari root proyek.

```sh
python3 scripts/benchmark.py --summary docs/benchmarks/macos-launch-1.json docs/benchmarks/macos-launch-2.json docs/benchmarks/macos-launch-3.json
```

| Rincian peluncuran hingga jendela (ms) | Minimum | Median | Maksimum |
| --- | ---: | ---: | ---: |
| Peluncuran hingga main | 453,608 | 459,498 | 698,634 |
| Persiapan sebelum GPUI | 0,275 | 0,284 | 0,482 |
| Pembuatan aplikasi hingga callback run | 80,558 | 84,082 | 232,426 |
| Inisialisasi gpui-kit | 5,226 | 5,272 | 9,509 |
| Tema dan pintasan | 6,744 | 7,306 | 10,911 |
| Opsi dan pembukaan jendela hingga callback | 48,492 | 51,225 | 85,461 |

Durasi di `gui.launch_stages_us` merinci tahap `gui.startup_stages_us.launch_to_window`. Jumlah enam bagian harus sama dengan durasi tahap induk per proses. Pengukuran berakhir saat GPUI memanggil callback pembuatan jendela, sebelum Gitok membuat entitas aplikasi.

Median peluncuran hingga callback jendela mencapai 604,295 ms. Pada ketiga proses, bagian terlama berlangsung dari pencatatan waktu di program tes hingga awal `main`. Interval ini mencakup pekerjaan program tes sebelum proses berjalan serta pemuatan executable. Untuk memisahkannya dari biaya GPUI, ukur juga peluncuran biner yang sama dengan `--version` melalui program tes dan secara langsung.

Startup total berkisar 982,985–1.467,713 ms dengan median 1.039,946 ms. Hanya satu dari tiga proses berada di bawah satu detik. Cache OS tetap dipertahankan. Perbedaan dengan pengukuran sebelumnya belum membuktikan percepatan karena perubahan kali ini hanya menambahkan pencatatan waktu.

## Peluncuran tanpa GUI di macOS

Jalankan `python3 scripts/benchmark.py --version-probe > versi.json` untuk mengukur biner release dari pemanggilan proses sampai keluar setelah menampilkan versi. Kompilasi dan penyiapan repo tidak dihitung. Durasi ini mencakup eksekusi setelah masuk main, sehingga tidak setara dengan waktu sebelum main pada pengujian GUI.

[Seri pertama](macos-version.json) dijalankan dalam dua langkah dan [seri kedua](macos-version-2.json) memakai perintah di atas. Keduanya memakai biner identik. Setiap median mencakup enam proses termasuk sampel pertama.

| Kondisi | Seri 1 (ms) | Seri 2 (ms) |
| --- | ---: | ---: |
| Program tes dengan lingkungan bawaan Cargo | 20,053 | 5,156 |
| Program tes dengan lingkungan repo sementara | 13,654 | 5,298 |
| Python langsung di luar Cargo | 15,971 | 6,690 |

Program tes bergantian membalik urutan pasangan. Peluncuran pertama tiap seri selalu memakai lingkungan bawaan Cargo dan memakan 1.089 serta 636 ms. Python menjalankan pengukuran langsung setelah seluruh pasangan selesai. Cache OS dipertahankan. Data belum memisahkan pengaruh urutan dari lingkungan proses. Ulangi dengan kondisi awal berbeda sebelum menarik kesimpulan.
