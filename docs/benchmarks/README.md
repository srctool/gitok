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

## Latensi input dan presentasi animasi

Gunakan sesi desktop aktif. Biarkan jendela Gitok Dev di depan, tanpa mengetik atau menggerakkan mouse selama pengukuran. Profil ini memakai fitur opsional `frame-metrics` untuk mengaktifkan profiler GPUI. Jalankan tiga proses terpisah pada layar yang sama.

```sh
python3 scripts/benchmark.py --frames --release > frames-1.json
python3 scripts/benchmark.py --frames --release > frames-2.json
python3 scripts/benchmark.py --frames --release > frames-3.json
python3 scripts/benchmark.py --summary frames-1.json frames-2.json frames-3.json
```

- Setelah satu putaran pemanasan, tes membuka palet sepuluh kali. Setiap sampel mengukur waktu dari input yang memicu perubahan hingga GPUI selesai mengirim frame ke sistem tampilan. Tes memeriksa fokus palet dan mengharuskan tepat satu sampel per pintasan. Penutupan palet dan jeda 350 ms antartindakan berada di luar pengukuran latensi.
- Untuk animasi, tes mengizinkan gerak dan memperlambat fetch di repo sementara. Setelah jeda 200 ms, tes mengambil selisih histogram presentasi selama sekitar satu detik. Tidak ada render paksa di dalam interval tersebut. GPUI hanya menghitung interval animasi berturut-turut saat jendela aktif. Jumlah render komponen dapat berbeda dari jumlah presentasi.
- `fetch_intervals_ns` menyimpan pasangan batas atas interval dalam nanodetik dan frekuensi. FPS dihitung dari jumlah interval dibagi total durasi interval dalam detik. P95 memakai peringkat terdekat ke atas dengan memperhitungkan frekuensi. Periksa juga durasi sampel dan total durasi interval untuk melihat seberapa banyak waktu yang terwakili. Interval pertama dapat dimulai sebelum pengambilan sampel.
- `refresh_ns` mencatat interval layar yang dilaporkan GPUI, bila tersedia. Pada layar dengan refresh rate variabel, nilainya menggambarkan kemampuan maksimum. `draws` dan `draw_p95_ns` mencatat jumlah render serta durasi render p95 selama sampel animasi. Antrean input OS sebelum GPUI dan waktu hingga piksel benar-benar terlihat di panel tidak terukur.

### Membandingkan callback frame dan presentasi

Untuk memisahkan penjadwalan dari waktu menggambar, jalankan `python3 scripts/benchmark.py --pacing --release > pacing.json` lalu `python3 scripts/benchmark.py --summary pacing.json`. Gunakan kondisi desktop yang sama dengan `--frames`. Pengukuran ini mengganti pintasan palet dengan dua fase sebelum fetch.

1. GPUI menjadwalkan callback berikut dari setiap callback tanpa meminta gambar ulang.
2. Setiap callback juga meminta gambar ulang jendela dengan `refresh`.

Setiap fase menyimpan waktu callback sejak awal fase dan durasi aktual dalam nanodetik. Frekuensi dihitung dari jumlah callback dibagi durasi. Nol berarti tidak ada callback selama fase tersebut. Angka ini mengukur penjadwalan, bukan presentasi. Lihat FPS pada fase fetch yang terpisah. Laporan menyimpan mode daya dan kondisi termal menurut GPUI. Skrip menolak penggabungan laporan jika kedua kondisi, mode uji, atau interval layar berbeda.

Pada [satu proses macOS](macos-pacing-1.json) dengan binary release dan runner `flows` yang sudah dikompilasi, GPUI melaporkan layar 120 Hz, mode `LowPower` dan kondisi termal `Nominal`. Callback tanpa refresh mencapai 30,479 Hz, dengan refresh 29,556 Hz, dan animasi fetch 29,997 FPS. GPUI 0.3.0 menetapkan `WindowOptions::low_power_frame_interval` bawaan 33.333 µs. Angka ini konsisten dengan pengaturan tersebut. Hasil ini belum menguji sasaran 60 FPS pada mode daya normal. Jalankan ulang pada perangkat yang melaporkan mode daya normal dan bandingkan laporan secara terpisah.

### Pengukuran ulang 31 Desember 2026

Gitok Dev 0.2.4 pada `aa87266`, profil release dengan `frame-metrics`,
macOS 27.2.1, Apple M3 Pro, RAM 18 GiB dan jendela 900 × 540.
GPUI melaporkan `LowPower`, kondisi termal `Nominal` serta interval
layar 8.333.333 ns (120 Hz). Tiap proses memakai repo dan pengaturan baru.
Cache OS dipertahankan.

Sebelum mengukur, tes menunggu fokus stabil satu detik dengan batas waktu
sepuluh detik. Perpindahan fokus setelah pengukuran dimulai membatalkan
hasil. Dari enam percobaan latensi, dua kehilangan fokus dan satu gagal
mencatat frame untuk pintasan ketiga. Ketiganya dikeluarkan.

| Proses | Median input (ms) | Maksimum input (ms) | Interval p95 (ms) | Presentasi fetch (FPS) |
| --- | ---: | ---: | ---: | ---: |
| [1](macos-lowpower-frames-1.json) | 8,638 | 10,166 | 34,439 | 29,975 |
| [2](macos-lowpower-frames-2.json) | 10,215 | 13,206 | 34,275 | 29,968 |
| [3](macos-lowpower-frames-3.json) | 9,617 | 11,772 | 34,734 | 30,006 |

Semua 30 sampel input palet berada di bawah 100 ms. Median gabungan
9,589 ms. [Pengukuran callback terpisah](macos-lowpower-pacing-1.json)
mencatat 30,548 Hz tanpa refresh, 29,529 Hz dengan refresh dan presentasi
29,991 FPS. Target 60 FPS belum tercapai pada mode ini. Jalankan ulang
pada mode daya normal dan simpan hasilnya secara terpisah.

```sh
python3 scripts/benchmark.py --summary docs/benchmarks/macos-lowpower-frames-*.json
python3 scripts/benchmark.py --summary docs/benchmarks/macos-lowpower-pacing-1.json
```

### Startup dan kondisi diam 31 Desember 2026

Ketiga proses berikut memakai mesin dan biner Dev release yang sama
(`aa87266`, fitur `frame-metrics`). Pengukuran ini memakai runner `flows`
yang sudah dibangun. Mode daya dan termal tidak direkam dalam skenario
ini. Pengaturan dan proyek baru dibuat per proses, cache OS tetap ada,
dan kedua repo dibuka sebelum mengukur perpindahan.

```sh
python3 scripts/benchmark.py --reuse-release "$FLOWS" > idle.json
python3 scripts/benchmark.py --summary docs/benchmarks/macos-idle-[123].json
```

Gunakan path executable `flows` yang tercetak ketika menjalankan
`cargo test --locked -p gitok-app --test flows --release --features frame-metrics --no-run`.
Pastikan biner `target/release/gitok` berasal dari build yang sama.

| Proses | Startup (ms) | CPU diam (%) | Median RAM (MB) | Render saat diam (9 dtk) | Median perpindahan repo (µs) |
| --- | ---: | ---: | ---: | ---: | ---: |
| [1](macos-idle-1.json) | 635,125 | 0,330 | 126,542 | 1 | 936,5 |
| [2](macos-idle-2.json) | 877,919 | 0,165 | 126,886 | 1 | 744 |
| [3](macos-idle-3.json) | 742,432 | 4,297 | 126,304 | 27 | 1283,5 |

Dua proses memenuhi target CPU di bawah 1%. Proses ketiga juga mencatat
lebih banyak render. Sampel CPU mencakup sekitar enam dari sembilan detik
penghitungan render, sehingga penyebab lonjakan belum diketahui. Untuk pelacakan berikutnya, skrip menyimpan durasi aktual dan persentase
CPU tiap interval dua detik di `idle.intervals`. CPU keseluruhan tetap
dihitung dari selisih waktu CPU dibagi durasi pengamatan penuh. Ketiga
laporan di atas dibuat sebelum penambahan interval. Periksa perubahan
fokus dan waktu render selama pengambilan sampel.
Semua median RAM dan perpindahan repo berada di bawah target. Pengukuran
startup dingin masih diperlukan.

[Uji pencatatan interval](macos-idle-intervals.json) memakai biner yang
sama dengan tiga proses di atas. Skrip baru mencatat CPU 0,983%, 0% dan
0% selama 6,071 detik, dengan rata-rata tertimbang 0,329% dan satu render
dalam sembilan detik. Lonjakan sebelumnya belum terulang.

### Pengukuran dengan adaptor daya 31 Desember 2026

Gitok Dev 0.2.4, basis `43ce3d7` beserta perubahan lokal login deployment,
profil release dengan `frame-metrics`, macOS 27.2.1, Apple M3 Pro, RAM 18 GiB,
jendela 900 × 540. Tiap proses memakai proyek dan pengaturan baru dengan cache
OS dipertahankan. GPUI mencatat kondisi termal `Nominal` dan daya `Unknown`.
Di macOS, GPUI melaporkan `Unknown` saat Low Power Mode nonaktif karena
API yang dipakai tidak membedakan Automatic dan High Power.

| Proses | Startup (ms) | CPU diam (%) | Median RAM (MB) | Awal render (ms) | Durasi render (µs) | Median perpindahan repo (ms) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [1](macos-trace-idle-1.json) | 2074,108 | 0,164 | 125,264 | 1192,108 | 366 | 1,045 |
| [2](macos-trace-idle-2.json) | 581,623 | 0,330 | 125,903 | 1152,475 | 538 | 1,099 |
| [3](macos-trace-idle-3.json) | 665,246 | 0,164 | 125,977 | 1158,438 | 628 | 1,258 |

Selama fase diam, ketiga jendela selalu aktif. Tiap proses merender sekali
pada interval pertama. CPU pada interval itu 0,487%, 0,985% dan 0,494%.
Pada dua interval berikutnya, waktu CPU dari `ps` tidak bertambah.
Lonjakan 4,297% belum terulang dan penyebabnya belum diketahui. Startup
pertama melampaui target. Sebanyak 1651,905 ms terpakai hingga pembuatan
jendela, termasuk 866,642 ms sebelum `main`. Cache OS tidak dikosongkan,
sehingga ketiga proses belum mengukur startup dingin.

`gui.idle_events` mencatat kondisi daya dan termal di awal dan akhir fase,
status awal jendela, waktu perubahan fokus dan pasangan waktu mulai serta
durasi render dalam mikrodetik. Skrip menyelaraskan jam kedua proses
saat fase dimulai, lalu memakai waktu monoton. Interval CPU mencakup
awal dan mengecualikan akhir. Render yang melewati batas dihitung sekali
ketika mulai, dengan durasi dibagi sesuai waktu yang masuk tiap interval.
Durasi render adalah waktu berlalu di komponen utama. Waktu CPU mencakup
semua thread proses. Peristiwa di luar ketiga interval tetap ada dalam JSON.

| Proses pada 120 Hz | Median input (ms) | Maksimum input (ms) | Interval p95 (ms) | Presentasi fetch (FPS) |
| --- | ---: | ---: | ---: | ---: |
| [1](macos-ac-frames-1.json) | 14,524 | 19,661 | 9,798 | 119,926 |
| [2](macos-ac-frames-2.json) | 14,504 | 16,859 | 9,748 | 119,846 |
| [3](macos-ac-frames-3.json) | 11,792 | 18,285 | 9,601 | 117,136 |

Seluruh 30 sampel input palet di bawah 100 ms, dengan median gabungan
13,705 ms. Ketiga proses melampaui 60 FPS. [Uji callback](macos-ac-pacing-1.json)
mencatat 120,055 Hz tanpa refresh, 120,028 Hz dengan refresh dan presentasi
119,304 FPS. Bandingkan secara terpisah dengan hasil `LowPower` sekitar
30 FPS di atas. Kedua seri memakai revisi berbeda.

```sh
python3 scripts/benchmark.py --summary docs/benchmarks/macos-trace-idle-*.json
python3 scripts/benchmark.py --summary docs/benchmarks/macos-ac-frames-*.json
python3 scripts/benchmark.py --summary docs/benchmarks/macos-ac-pacing-1.json
```

### Presentasi GPUI di macOS

Gitok Dev 0.2.1, kode dasar `00eba8a` dengan fitur pengukuran, profil release, macOS 27.2.1, Apple M3 Pro, RAM 18 GiB, jendela 900 × 540. GPUI melaporkan 120 Hz. Dua proses menghasilkan [sampel pertama](macos-frames-1.json) dan [sampel kedua](macos-frames-2.json). Percobaan lain kehilangan fokus atau tidak mencatat satu frame per pintasan, sehingga belum ada proses ketiga yang valid.

| Metrik | Proses 1 | Proses 2 |
| --- | ---: | ---: |
| Input palet median (ms) | 4,829 | 5,580 |
| Input palet maksimum (ms) | 8,700 | 9,617 |
| Interval animasi | 31 | 32 |
| Interval p95 (ms) | 33,817 | 33,505 |
| Render p95 (ms) | 1,630 | 1,156 |
| Presentasi selama animasi aktif (FPS) | 29,992 | 29,994 |

Seluruh 20 sampel palet di bawah 100 ms. Kedua proses berada di bawah target 60 FPS selama fetch. Durasi render p95 kurang dari 2 ms, sehingga pengukuran berikutnya perlu memisahkan waktu menunggu frame dari pekerjaan render.

## Uji beban proyek besar

Untuk mengukur pemindaian dan scroll di jendela Gitok Dev, jalankan perintah berikut tiga kali dengan nama berkas berbeda. Gunakan `--release` untuk profil teroptimasi. Setiap proses membuat proyek baru di folder sementara.

```sh
python3 scripts/benchmark.py --load --release > beban-1.json
python3 scripts/benchmark.py --load --release > beban-2.json
python3 scripts/benchmark.py --load --release > beban-3.json
python3 scripts/benchmark.py --summary beban-1.json beban-2.json beban-3.json
```

[Penyiapan proyek](../../crates/gitok-app/tests/flows.rs) membuat 10.000 commit linear dengan `git fast-import`. Commit terakhir menyertakan 3.000 berkas teks dan 200 submodule satu tingkat yang diklon dari satu repo lokal. Tes mengubah semua berkas teks tanpa staging. [Skenario GUI](../../crates/gitok-app/src/app/flows/load.rs) memeriksa status 201 repo, jumlah perubahan dan jumlah commit yang dimuat.

- Gitok lebih dulu membuka proyek kecil. Pengukuran buka proyek besar dan pindai ulang mencakup pembacaan workspace sampai gambar eksplisit selesai. Pemeriksaan kesiapan berjarak 50 ms. Waktu pembuatan proyek dan startup aplikasi dikecualikan.
- History memuat halaman awal 200 commit. Tes kemudian menaikkan batas ke 10.000 dan membaca seluruh daftar sekali. Kedua waktu diukur terpisah.
- Setiap daftar digulir 30 kali ke bawah dan 30 kali kembali ke atas. Tiap sampel mengukur waktu dari permintaan pindah baris sampai gambar eksplisit selesai. Tes memeriksa perubahan posisi dan memberi jeda 16 ms di luar sampel. Angka ini tidak mengukur FPS monitor. P95 memakai peringkat ke-57 dari 60 sampel terurut. Tabel merangkum statistik tiap proses.
- RSS hanya mencakup proses Gitok. Pengambilan sampel dimulai 300 ms sebelum membuka proyek besar dan berlanjut hingga akhir skenario, dengan jeda 50 ms setelah tiap pembacaan. Puncak singkat dapat terlewat.
- Git berjalan langsung. Skrip menghitung sesi Git Trace2 dan interval yang bertumpang tindih dari `start` sampai `atexit`, termasuk proses anak Git. Penulisan trace ikut menambah beban. Trace mentah dihapus bersama folder sementara. JSON menyimpan jumlah proses, waktu render dan sampel RSS.

### Stage dan commit di workspace besar

Setelah scroll History, `--load` menyimpan draft induk dan memilih repo pertama, repo terakhir, induk, lalu repo terakhir. Tiap perpindahan diukur hingga render eksplisit pertama. Tes kemudian menambah satu file di submodule terakhir, melakukan stage dan commit melalui aksi Gitok, lalu kembali ke induk. Waktu stage dan commit mencakup pembacaan ulang status dan render. Tes memeriksa isi commit, kebersihan submodule, draft, HEAD dan indeks induk, serta 3.000 perubahan semula dan satu perubahan pointer submodule.

Hasil Gitok Dev 0.2.1 pada basis `08762a8` dengan pengukuran REL-01, profil release, macOS 27.2.1, Apple M3 Pro, RAM 18 GiB, Git 2.51.0, jendela 900 × 540. Lihat [proses 1](macos-workflow-1.json), [proses 2](macos-workflow-2.json) dan [proses 3](macos-workflow-3.json). Gunakan `python3 scripts/benchmark.py --summary docs/benchmarks/macos-workflow-*.json` pada shell yang memperluas wildcard.

| Uji beban | Minimum | Median | Maksimum |
| --- | ---: | ---: | ---: |
| Buka proyek (ms) | 3754,252 | 4328,796 | 5824,292 |
| Pindai ulang (ms) | 2912,494 | 4174,919 | 5358,858 |
| Pindah repo median (ms) | 2,525 | 2,559 | 2,873 |
| Stage submodule (ms) | 3553,343 | 3661,267 | 3770,398 |
| Commit submodule (ms) | 3200,987 | 4127,203 | 4898,998 |
| Puncak RSS Gitok (MB) | 112,247 | 117,391 | 125,993 |

Setiap proses mencatat 1.007 sesi Git saat membuka proyek dan 1.007 saat memindai ulang. Fase alur submodule mencatat 3.238 sesi dengan maksimum enam sesi bersamaan, termasuk pemeriksaan Git oleh tes. Tahap ini mencakup pemindaian setelah penambahan file serta pembacaan setelah stage dan commit. Untuk menelusuri sumber biaya, laporan baru juga memisahkan tiga bagian alur ini dalam `resources.operations`. Kolom `read` mencakup pemindaian setelah file ditambahkan. Kolom `stage` dan `commit` mencakup aksi beserta pembacaan status sesudahnya. Perintah Git yang memeriksa hasil tes berada di luar ketiga bagian tersebut. Jumlah per bagian merupakan bagian dari total alur submodule, sehingga tidak perlu dijumlahkan lagi dengan total.

[Satu proses tambahan](macos-operations-1.json) pada basis `ba2d53a` dengan rincian Trace2 mencatat 1.007 sesi saat membaca ulang, 1.008 saat stage, dan 1.014 saat commit. Ketiganya termasuk dalam total 3.238 sesi. Untuk menilai optimasi, bandingkan dengan perintah `python3 scripts/benchmark.py --summary docs/benchmarks/macos-operations-1.json` dan ulangi skenario pada perubahan berikutnya. Pastikan perubahan repo lain tetap terdeteksi bila cakupan pemindaian diubah.

### Hasil macOS dengan profil release

Gitok Dev 0.2.1, kode dasar `e66200a` dengan pengukuran ENG-08, macOS 27.2.1, Apple M3 Pro, RAM 18 GiB, Git 2.51.0, jendela 900 × 540. Cache OS dipertahankan. Data mentah tersedia untuk [proses 1](macos-load-1.json), [proses 2](macos-load-2.json) dan [proses 3](macos-load-3.json).

| Uji beban | Minimum | Median | Maksimum |
| --- | ---: | ---: | ---: |
| Buka proyek (ms) | 2240,689 | 3107,183 | 4004,668 |
| Pindai ulang (ms) | 1874,859 | 2551,034 | 2713,388 |
| Halaman awal History (ms) | 52,936 | 53,104 | 58,024 |
| Seluruh History (ms) | 103,808 | 104,978 | 105,670 |
| Scroll Changes median (ms) | 2,093 | 2,138 | 2,381 |
| Scroll Changes p95 (ms) | 4,355 | 4,711 | 5,721 |
| Scroll History median (ms) | 1,583 | 1,722 | 1,734 |
| Scroll History p95 (ms) | 2,008 | 3,419 | 3,464 |
| Puncak RSS Gitok (MB) | 114,754 | 116,638 | 120,734 |
| Proses Git saat buka | 1007 | 1007 | 1007 |
| Puncak Git aktif saat buka | 6 | 8 | 8 |
| Proses Git saat pindai ulang | 1007 | 1007 | 1007 |
| Puncak Git aktif saat pindai ulang | 6 | 6 | 7 |
| Proses Git saat scroll dan riwayat | 2 | 2 | 2 |
| Puncak Git aktif saat scroll dan riwayat | 1 | 1 | 1 |

Setiap pemindaian menjalankan 1.007 proses Git untuk 201 repo. Paling banyak delapan proses aktif bersamaan. Sebelum mengubah batas paralelisme, ukur perintah mana yang bisa dihindari saat repo tidak berubah. Waktu buka bervariasi dari 2,24 hingga 4,00 detik. Ketiga pengukuran ini dilakukan di mesin kerja aktif, termasuk pemeriksaan Clippy menjelang akhir pengukuran ketiga.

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

## Urutan peluncuran dan pengaruh Cargo di macOS

Pengujian ini memakai Gitok Dev release pada kode dasar `3f52430` dengan pengaturan urutan tambahan. Seluruh seri memakai biner dengan isi yang sama. Cache OS dipertahankan. Jalankan dari root proyek dengan direktori target standar.

```sh
cargo test --locked --release -p gitok-app --test flows --no-run
python3 scripts/benchmark.py --version-probe --first standalone > standalone.json
python3 scripts/benchmark.py --version-probe --first fixture > fixture.json
python3 scripts/benchmark.py --version-probe --first direct > direct.json
```

Untuk [enam seri](macos-order.json), ulangi tiga perintah Python dalam urutan terbalik setelah putaran pertama. Setiap seri berisi enam peluncuran langsung oleh Python dan enam pasangan oleh program tes. Program tes bergantian membalik urutan di setiap pasangan.

- `standalone` menjalankan enam sampel Python sebelum memanggil Cargo. Pasangan pertama kemudian diawali dengan lingkungan bawaan. Gunakan `--binary PATH` bila biner release berada di lokasi lain. Skrip memeriksa lokasi, versi dan isi biner setelah Cargo berjalan.
- `fixture` memulai pasangan pertama dengan lingkungan repo sementara. `direct` memakai lingkungan bawaan Cargo lebih dahulu. Keduanya menjalankan sampel Python setelah program tes selesai.

| Urutan awal | Python pertama (ms) | Proses pertama dari program tes (ms) | Median 11 proses berikutnya dari program tes (ms) |
| --- | ---: | ---: | ---: |
| standalone | 1.167,171 | 598,710 | 11,465 |
| fixture | 8,003 | 565,887 | 7,589 |
| direct | 8,198 | 860,983 | 5,636 |
| direct | 7,251 | 499,153 | 6,687 |
| fixture | 7,594 | 778,733 | 6,933 |
| standalone | 6,694 | 673,494 | 7,111 |

Peluncuran pertama dari program tes tetap lambat dengan kedua lingkungan. Median gabungan 66 peluncuran berikutnya adalah 7,001 ms. Dua kontrol membantu mempersempit penyebabnya.

1. [Program tes tanpa Cargo](macos-harness.json). Setelah satu kali `cargo test --locked --release -p gitok-app --test flows --no-run`, salin lokasi executable flows yang dicetak Cargo ke variabel shell `FLOWS`. Jalankan `GITOK_BENCHMARK_VERSION=direct "$FLOWS" run` lalu ulangi dengan nilai fixture, fixture dan direct. Waktu peluncuran Gitok pertama di setiap seri berturut-turut 491, 7, 6 dan 6 ms.
2. [Peluncuran langsung sebelum dan sesudah Cargo](macos-rebuild.json). Tiga kali, ukur dua pemanggilan `target/release/gitok --version`, ulangi perintah Cargo dengan `--no-run`, lalu ukur dua pemanggilan lagi. Periksa inode dan waktu modifikasi dengan `stat` serta isi dengan `git hash-object target/release/gitok` sebelum dan sesudah Cargo. Inode berubah di semua percobaan sementara isi dan waktu modifikasi tetap sama. Setelah Cargo, peluncuran pertama memakan 508–605 ms dan kedua 9–11 ms.

Pada mesin ini, menjalankan Cargo kembali sebelum setiap sampel menambah biaya peluncuran yang juga terlihat tanpa GUI. Pengukuran belum menjelaskan mekanisme internal macOS yang menyebabkan jeda itu.

## GUI dengan biner yang dipakai ulang

Setelah membangun program tes satu kali seperti di atas, pakai lokasi executable flows yang dicetak Cargo. Pastikan program tes dan `target/release/gitok` berasal dari build yang sama. Mode ini tidak membangun ulang kode. Nilai `base` menunjukkan HEAD saat pengukuran, sedangkan `binary_blob` mengidentifikasi isi biner Gitok yang dipakai.

```sh
for n in 1 2 3; do
    python3 scripts/benchmark.py --reuse-release "$FLOWS" > "reuse-$n.json" || exit 1
done
python3 scripts/benchmark.py --summary reuse-1.json reuse-2.json reuse-3.json
```

Pada [proses pertama](macos-reuse-1.json), [kedua](macos-reuse-2.json) dan [ketiga](macos-reuse-3.json), biner Gitok sudah pernah dijalankan dengan `--version`. Cache OS tetap dipertahankan. Program tes tetap membuat repo dan salinan program perantara Git baru setiap kali dijalankan.

| Tahap (ms) | Minimum | Median | Maksimum |
| --- | ---: | ---: | ---: |
| Peluncuran hingga main | 7,117 | 9,531 | 29,331 |
| Pembuatan aplikasi hingga callback run | 96,187 | 384,522 | 661,249 |
| Pemeriksaan Git | 204,124 | 285,828 | 904,095 |
| Pembacaan dan pemasangan proyek | 218,125 | 348,362 | 596,390 |
| Startup total | 604,851 | 1.458,524 | 2.625,218 |

Median waktu sebelum main jauh lebih kecil dibandingkan 459,498 ms pada seri sebelumnya yang menjalankan Cargo setiap kali. Hanya satu proses memenuhi target startup total. Pengukuran ini tidak menguji startup dingin. Untuk menilai kontribusi perantara Git, bandingkan hasil dengan skenario yang memakai Git langsung pada proyek dan pengaturan sementara yang sama.

## Pengaruh perantara Git pada startup macOS

Untuk membandingkan tiga cara menjalankan Git, bangun program tes dan Gitok Dev satu kali. Isi variabel shell `FLOWS` dengan lokasi executable flows yang dicetak oleh perintah pertama.

```sh
cargo test --locked --release -p gitok-app --test flows --no-run
python3 scripts/benchmark.py --reuse-release "$FLOWS" --compare-git > git-startup.json
```

[Data 12 peluncuran](macos-git.json) memakai profil release dari kode dasar `67bd668` dengan tambahan mode perbandingan. Skrip menjalankan Gitok dengan `--version` sekali sebelum GUI. Semua peluncuran memakai proyek sementara yang sama (repo induk dan dua submodule), pengaturan baru per proses, serta cache OS yang dipertahankan. Pengukuran berhenti sesudah proyek awal terpasang dan jendela digambar. Tes memeriksa lokasi Git serta ketersediaan status ketiga repo. Seluruh proses melaporkan Git 2.51.0.

Program tes menyalin perantara Git satu kali per putaran. Pada putaran 1 dan 3, Git langsung dijalankan lebih dahulu. Pada putaran 2 dan 4, Git langsung dijalankan terakhir. Perantara baru selalu diuji sebelum salinan yang sama dipakai ulang. Setiap angka di bawah adalah median empat proses dalam milidetik.

| Kondisi | Pemeriksaan Git | Pembacaan dan pemasangan proyek | Startup total |
| --- | ---: | ---: | ---: |
| Git langsung (`direct`) | 82,85 | 142,89 | 436,24 |
| Perantara baru (`fresh`) | 237,29 | 237,56 | 748,99 |
| Perantara dipakai ulang (`reused`) | 88,82 | 181,40 | 491,86 |

Median startup dengan perantara baru lebih tinggi sekitar 313 ms dibandingkan Git langsung. Selisih median pemeriksaan Git menyusut dari 154 ms menjadi 6 ms ketika perantara dipakai ulang. Selisih ini mencerminkan kondisi pengujian, termasuk urutan pemakaian. Keempat peluncuran Git langsung berlangsung 403–474 ms. Target startup dingin masih perlu diuji dengan kondisi cache yang terkontrol.

Berkas perbandingan berisi `runs` dan `medians_us` dalam mikrodetik. Gunakan hasil tersebut langsung. Opsi `--summary` ditujukan untuk laporan GUI lengkap yang menyertakan pengukuran interaksi dan idle.

## Peluncuran pertama dan berulang dengan Git langsung

Bangun Gitok Dev dan program tes sekali dengan `cargo test --locked --release -p gitok-app --test flows --no-run`. Simpan lokasi executable flows dari keluaran Cargo ke variabel shell `FLOWS`, lalu jalankan dari root proyek.

```sh
python3 scripts/benchmark.py --reuse-release "$FLOWS" --compare-launch > first-repeat.json
```

[Delapan pengukuran macOS](macos-first-repeat.json) memakai kode dasar `ae5f2b7` dengan tambahan mode ini. Setiap putaran menyalin biner Gitok Dev release ke lokasi sementara baru dan meluncurkan berkas itu dua kali. Waktu penyalinan berada di luar pengukuran. Gitok tidak dijalankan dengan `--version` sebelumnya. Pemeriksaan Git saat startup tetap berjalan. Semua proses memakai Git 2.51.0 langsung, repo sementara yang sama dan pengaturan baru per proses.

| Pasangan | Startup pertama (ms) | Startup kedua (ms) | Hingga main pertama (ms) | Hingga main kedua (ms) |
| --- | ---: | ---: | ---: | ---: |
| 1 | 2.059,19 | 568,15 | 767,83 | 9,98 |
| 2 | 1.333,32 | 527,19 | 825,61 | 15,50 |
| 3 | 1.835,99 | 473,81 | 1.435,38 | 8,52 |
| 4 | 1.342,28 | 466,94 | 941,98 | 8,21 |
| Median | 1.589,13 | 500,50 | 883,80 | 9,25 |

Keempat peluncuran pertama melebihi satu detik. Keempat peluncuran kedua berada di bawah satu detik. Pada pasangan 2–4, durasi setelah masuk main justru sedikit lebih singkat pada peluncuran pertama. Pada pasangan 1, durasi setelah masuk main juga lebih lama (1.291 ms dibandingkan 558 ms).

Cache OS dipertahankan dan proyek sudah disiapkan oleh program tes. Hasil ini mengukur efek gabungan urutan peluncuran dan penggunaan salinan executable baru. Kontrol berikut mengulang urutan yang sama dengan satu berkas. Target startup dingin pada perangkat acuan masih terbuka.

### Kontrol dengan satu executable

```sh
python3 scripts/benchmark.py --reuse-release "$FLOWS" --compare-launch --fixed-binary > fixed.json
```

[Delapan peluncuran kontrol](macos-fixed.json) memakai satu salinan untuk seluruh putaran. Label `first` dan `repeat` menunjukkan posisi dalam setiap pasangan. Hanya proses pertama dari delapan yang memakai berkas yang belum pernah dijalankan. Isi biner sama dengan seri empat salinan.

| Metrik | Proses pertama | Median proses 2–8 | Rentang proses 2–8 |
| --- | ---: | ---: | ---: |
| Startup total (ms) | 3.173,80 | 534,37 | 509,96–862,75 |
| Peluncuran hingga main (ms) | 834,62 | 15,65 | 7,68–29,13 |

Jeda sebelum main tidak muncul lagi pada awal pasangan berikutnya. Di Mac ini, jeda tersebut berkaitan dengan pemakaian pertama berkas baru. Proses pertama juga menghabiskan 2.339 ms setelah masuk main, sehingga jeda sebelum main hanya menjelaskan sebagian durasi startup. Dari waktu setelah main tersebut, 893 ms terpakai untuk opsi dan pembukaan jendela, 642 ms hingga callback run GPUI, 405 ms untuk pemeriksaan Git dan 233 ms untuk membaca serta memasang proyek. Pengujian ini belum menentukan penyebab di tingkat OS.

### Waktu pembuatan opsi jendela dan pembukaan GPUI

[Kontrol delapan peluncuran di macOS](macos-window.json) mengulang `--compare-launch --fixed-binary` pada kode dasar `bf1119b` dengan pencatatan tambahan. Opsi jendela dibuat sebelum pemanggilan `gpui_kit::open_window`. Tahap pembukaan berakhir ketika callback GPUI mulai berjalan. Keduanya diukur sebelum Gitok membuat entitas aplikasi dan sebelum frame pertama tampil.

| Metrik | Proses pertama | Median proses 2–8 | Rentang proses 2–8 |
| --- | ---: | ---: | ---: |
| Pembuatan opsi (ms) | 0,078 | 0,070 | 0,057–0,146 |
| Pembukaan hingga callback (ms) | 259,249 | 42,801 | 37,233–61,468 |
| Startup total (ms) | 2.600,454 | 484,392 | 398,794–594,413 |

Pada setiap proses, jumlah `options` dan `open_to_callback` di `window_stages_us` sama dengan `launch_stages_us.open_window`. Pembuatan opsi selalu di bawah 0,15 ms. Variasi pada tahap gabungan ini terutama terjadi selama pembukaan jendela. Pengujian ini memakai cache OS yang dipertahankan.
