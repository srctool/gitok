# Rencana pengembangan Gitok

**Repository utama** · [srctool/gitok](https://github.com/srctool/gitok) · [Issues](https://github.com/srctool/gitok/issues) · [Pull requests](https://github.com/srctool/gitok/pulls)

Mulai dari [persiapan repo](#persiapan-repo), lalu kerjakan `REF-P0` hingga `REF-P3` secara berurutan. **Implementasi fitur dan animasi dimulai setelah semua pemeriksaan refactoring lulus.** Fitur pertama tetap `FEAT-01`.

## Panduan pelacakan

| Key | Daftar pekerjaan | Kapan dikerjakan |
| --- | --- | --- |
| REPO | [Riwayat dan dokumentasi](#persiapan-repo) | Pastikan riwayat dan commit acuan tersedia sebelum mengubah kode |
| REF | [Refactoring dan stabilisasi](#tahap-1-refactoring-dan-stabilisasi) | Mulai dari fondasi multiplatform dan [risiko kehilangan data](#perlindungan-data-dan-operasi-yang-terputus) |
| FEAT | [Fitur terjadwal](#tahap-2-pengembangan-fitur) · [Kandidat](#kandidat-fitur-tambahan) · [Ditunda](#ditunda-sampai-ada-kebutuhan-nyata) | Ikuti urutan versi |
| UX | [Interaksi dan aksesibilitas](#kualitas-interaksi-setelah-refactoring) | Sesudah refactoring, bersama fitur terkait |
| ENG | [Kualitas teknis](#kualitas-teknis) · [Target performa](#target-performa) | Sejak pengujian awal hingga rilis |
| REL | [Pemeriksaan rilis](#persiapan-rilis-stabil-v100) | Sebelum distribusi stabil |

Gunakan key yang sama di issue, commit, dan PR meskipun target versi berubah. Angka setelah titik menandai subtugas. Centang `[x]` setelah hasilnya diverifikasi, lalu tambahkan tautan PR, hasil tes, atau hash commit di samping tugas tersebut. Biarkan tugas yang terhambat tetap terbuka dan tulis penyebabnya.

**Aturan penamaan.** Semua nama dalam kode wajib menggunakan bahasa Inggris, termasuk nama fungsi, metode, variabel, parameter, konstanta, tipe, modul, file kode, tes, dan skenario pengujian. Ikuti [panduan penamaan](docs/pengembangan.md#bahasa-dan-penamaan) saat menulis dan meninjau kode.

## Roadmap versi

Versi di bawah merupakan target awal. Centang pekerjaan di bagian masing-masing setelah implementasi dan pengujian selesai.

| Target | Key | Fokus |
| --- | --- | --- |
| v0.1.x | REF-P0 - REF-P3 | Fondasi desktop multiplatform, refactoring, dan pengujian |
| v0.2.0 | FEAT-01, UX-01 - UX-04 | Settings, Auto Commit, pilihan agent, dan interaksi dasar |
| v0.3.0 | FEAT-02 - FEAT-05 | Auto Refresh, akses repo, pintasan, dan tampilan |
| v0.4.0 | FEAT-06 - FEAT-08 | Amend, undo, branch, clone, dan remote |
| v0.5.0 | FEAT-09 - FEAT-10 | Workspace multi-repo dan Smart Submodule Sync |
| v0.6.0 | FEAT-11 - FEAT-12 | Commit Graph, File History, dan Blame |
| v0.7.0 | FEAT-13 - FEAT-14 | AI Code Review dan Smart Commit Grouping |
| v0.8.0 | FEAT-15 - FEAT-16 | Conflict Resolver dan operasi Git lanjutan |
| v0.9.0 | FEAT-17 | Agent Worktrees |
| v1.0.0 | Rilis stabil | Performa, keandalan, signing, dan distribusi |

Mulai `UX-01` hingga `UX-04` pada komponen yang sudah ada di v0.2.0. Terapkan `UX-05` hingga `UX-18` saat fitur terkait tersedia. `FEAT-18` hingga `FEAT-46` adalah kandidat tanpa target versi. Untuk [Issues dan antrean pull request](#feat-18-issues-dan-antrean-pull-request-github), dukung GitHub terlebih dahulu. Prioritaskan `FEAT-19` dan `FEAT-20` saat mengevaluasi perluasan roadmap. Untuk [pengelolaan banyak proyek dan review kode](#prioritas-multi-proyek-dan-review-kode), mulai dari sidebar `FEAT-34` dan diff layar penuh `UX-16`. Switch tema aplikasi dicatat di `FEAT-36`.

## Persiapan repo

- [x] `REPO-01` Cocokkan URL [srctool/gitok](https://github.com/srctool/gitok) dengan [metadata Cargo](Cargo.toml) dan [pemeriksa update](crates/gitok-core/src/update.rs). Keduanya menggunakan URL yang sama.
- [x] `REPO-02` Pastikan salinan kerja memiliki riwayat Git yang benar. Saat diperiksa, folder lokal belum memiliki `.git`. Periksa riwayat remote dan branch utama. Jika sudah ada riwayat, bandingkan salinan lokal dengan clone terpisah dan pertahankan perubahan lokal termasuk `NEXT.md`. **Selesai 26 Desember 2026**: repo remote masih kosong, jadi tidak ada riwayat yang perlu dibandingkan. Riwayat lokal dimulai di branch `main`.
- [x] `REPO-03` Tetapkan commit acuan sebelum refactoring. Tinjau perubahan dan pengecualian artefak build, lalu catat hash commit, hasil tes awal, dan kegagalan yang sudah diketahui. **Selesai 26 Desember 2026**: commit acuan `b59a2a3`. Di macOS, fmt dan clippy bersih serta 75 tes lulus. Kegagalan yang sudah diketahui: `REF-P0.01`, `REF-P0.06`, dan `REF-P0.08`.
- [x] `REPO-04` Siapkan README berisi tujuan Gitok, prasyarat, cara menjalankan aplikasi, status tiap platform, dan tautan ke roadmap. **Selesai 26 Desember 2026**: [README](README.md). Semua tautannya diperiksa dan status platform diambil dari hasil kompilasi hari ini.
- [x] `REPO-05` Catat keputusan arsitektur beserta alasan dan konsekuensinya. Mulai dari pemisahan dua crate, penggunaan Git CLI, dan batas integrasi OS. **Selesai 26 Desember 2026**: [docs/keputusan.md](docs/keputusan.md) berisi empat keputusan. Letak kode khusus OS dicocokkan dengan isi crate.
- [x] `REPO-06` Siapkan CHANGELOG dengan bagian perubahan yang belum dirilis dan catatan per versi. **Selesai 26 Desember 2026**: [CHANGELOG](CHANGELOG.md). Belum ada versi yang dirilis, jadi baru berisi bagian **Belum dirilis**.
- [x] `REPO-07` Uji panduan development dari checkout bersih di macOS, Windows, dan Linux. Sertakan dependensi, cara build, menjalankan tes, dan diagnosis masalah umum per OS. **Selesai 26 Desember 2026**: CI menjalankan perintah di [panduannya](docs/pengembangan.md) dari checkout bersih di ketiga OS, dan putaran pertamanya tanpa cache. Pemasangan Visual Studio Build Tools belum dicoba sendiri, karena runner Windows sudah membawanya.
- [x] `REPO-08` Dokumentasikan prosedur build Dev dan production, penentuan versi, pembuatan paket, verifikasi, publikasi, serta pemulihan jika rilis bermasalah. **Selesai 26 Desember 2026**: [docs/rilis.md](docs/rilis.md). Paket universal macOS berhasil dibuat dan diverifikasi oleh skripnya. Langkah publikasi belum pernah dijalankan karena belum ada rilis.

## Tahap 1: Refactoring dan stabilisasi

Pertahankan dua crate yang ada. `gitok-core` menangani operasi Git tanpa GPUI. `gitok-app` menangani interaksi pengguna, koordinasi operasi, dan integrasi platform. Lakukan perubahan kecil yang bisa diuji satu per satu. Pertahankan perilaku yang ada kecuali untuk perbaikan bug yang disertai tes regresi.

### REF-P0: Fondasi multiplatform dan keamanan operasi Git

#### Mulai di sini: macOS, Windows, dan Linux

Mulai dengan matriks berikut sebelum mengubah state atau antrean. Hasil awal diperoleh dari macOS dengan `cargo check -p gitok-core --locked --target <target> --lib` dan pemeriksaan terpisah dengan `--tests`. Sejak `REF-P0.02`, CI juga menjalankan tes, membangun aplikasi, dan membuka jendela di macOS Apple Silicon, Windows, dan Linux. Kolom terakhir tetap perlu dicoba di komputer sungguhan.

| Target desktop awal | Library core | Kompilasi tes core | Uji native yang perlu disiapkan |
| --- | --- | --- | --- |
| macOS Apple Silicon · `aarch64-apple-darwin` | Lulus | Lulus | Aplikasi dari Finder dan terminal, Trash, pintasan, skala Retina |
| macOS Intel · `x86_64-apple-darwin` | Lulus | Lulus | Jalankan paket universal pada Mac Intel |
| Windows x64 · `x86_64-pc-windows-msvc` | Lulus | Lulus | Git for Windows, Recycle Bin, path drive dan UNC, skala layar |
| Linux x64 · `x86_64-unknown-linux-gnu` | Lulus | Lulus | Peluncur desktop dan terminal, X11 dan Wayland, dialog folder, Trash |

- [x] `REF-P0.01` Perbaiki empat error kompilasi Windows di [tests/parts.rs](crates/gitok-core/tests/parts.rs). Pisahkan penggunaan `PermissionsExt`, `from_mode`, dan symlink Unix dari skenario umum. Gunakan nama file valid pada tiap OS. Pertahankan tes stage, discard, dan perlindungan data di semua platform. **Selesai 26 Desember 2026**: `cargo check` dan clippy untuk target Windows kini bersih, termasuk semua tes. Nama file khas Windows ditaruh di satu tempat dan sudah dicoba di macOS. Skenario symlink dan izin file ada di modul khusus Unix. Tesnya sendiri baru akan berjalan di Windows lewat `REF-P0.02`.
- [x] `REF-P0.02` Siapkan CI native macOS, Windows, dan Linux sejak awal. Pisahkan hasil build dan tes `gitok-core`, build `gitok-app`, serta uji buka jendela GPUI. Catat versi Rust, Git, dependensi sistem, dan lingkungan grafis yang diuji. Ukur dukungan Wayland dan X11 secara terpisah. **Selesai 26 Desember 2026**: [Putaran CI kedua](https://github.com/srctool/gitok/actions/runs/51884903097) lulus seluruhnya: core dan aplikasi di macOS 15, Windows Server 2025, dan Ubuntu 24.04, dengan Rust 1.101.0 dan Git 2.56.1. Jendela terbuka di macOS, Windows (Microsoft Basic Render Driver), serta Linux X11 dan Wayland (llvmpipe, Mesa 25.2.8). Semuanya memakai perender perangkat lunak atau mesin virtual, jadi kartu grafis sungguhan belum terwakili.
- [x] `REF-P0.03` Audit [konversi path Git](crates/gitok-core/src/git.rs), [diff file baru](crates/gitok-core/src/diff.rs), dan [worktree](crates/gitok-core/src/worktree.rs). Uji path panjang, spasi, Unicode, huruf besar/kecil, separator, CRLF/LF, symlink, dan nama khusus OS. Verifikasi penggunaan `/dev/null` pada Git for Windows. Jangan gunakan string tampilan yang kehilangan informasi untuk menulis file. **Selesai 26 Desember 2026**: [tests/paths.rs](crates/gitok-core/tests/paths.rs) lulus di ketiga OS, termasuk path di atas 260 karakter dan diff file baru lewat `/dev/null` di Git for Windows. Dua bug diperbaiki: diff symlink baru yang menunjuk ke folder, dan worktree yang namanya memuat baris baru. Tes symlink hanya berjalan di macOS dan Linux, karena Git for Windows tidak membuatnya secara bawaan.
- [x] `REF-P0.04` Pastikan dua cara membuka worktree yang sama memakai antrean yang sama. Bedakan worktree berbeda yang berbagi repo Git. Uji path dari dialog folder, Git CLI, dan symlink agar operasi tidak salah sasaran. **Selesai 26 Desember 2026**: semua antrean berkunci pada akar repo yang dilaporkan Git. [Tesnya](crates/gitok-core/tests/paths.rs) membuka proyek dari subfolder, `..`, symlink, huruf besar/kecil yang berbeda, dan worktree yang didaftarkan lewat symlink. Semuanya menghasilkan akar yang sama.
- [x] `REF-P0.05` Uji penemuan Git dari [environment](crates/gitok-core/src/environment.rs) saat diluncurkan dari desktop atau terminal. Verifikasi executable dengan spasi, hook, Git LFS, SSH, credential helper, dan signing. Proses yang memerlukan input harus memberi tahu pengguna tanpa membekukan UI. **Selesai 26 Desember 2026**: [tests/launch.rs](crates/gitok-core/tests/launch.rs) lulus di macOS, Linux, dan Windows lewat [CI](https://github.com/srctool/gitok/actions/runs/51887931276). Isinya hook, Git LFS, signing, credential helper, SSH, dan Git di folder berspasi, untuk peluncuran dari desktop maupun terminal. Dua bug diperbaiki: commit yang menggantung karena hook atau GPG bertanya di terminal, dan SSH bawaan Windows yang menunggu jawaban di konsol tersembunyi. Pertanyaan seperti itu kini ditolak, dan pesannya menjelaskan cara mengatasinya. Tiga hal belum dicoba di Windows: jendela login Git Credential Manager, GPG, dan hook yang bertanya lewat konsol Windows, yang masih bisa membuat commit menunggu.
- [x] `REF-P0.06` Isolasi integrasi OS sesuai kebutuhan aktual. [Trash](crates/gitok-app/src/platform/trash.rs) kini hanya berfungsi di macOS. Gunakan Recycle Bin di Windows dan Trash desktop di Linux. Jika tidak tersedia, cegah discard yang memerlukannya sebelum file pertama diubah, jelaskan alasannya, dan jangan beralih ke hapus permanen. **Selesai 26 Desember 2026**: pemindahan sungguhan lulus di CI: Trash macOS, Trash Linux, dan Recycle Bin Windows. Tidak ada jalur hapus permanen. Di macOS juga diuji di disk APFS dan ExFAT sementara. Penolakan untuk drive jaringan di Windows sudah ada, tetapi belum dicoba dengan drive jaringan sungguhan. Crate yang dipakai adalah rilis terakhirnya, lihat [keputusan 5](docs/keputusan.md).

#### Perlindungan data dan operasi yang terputus

Setiap skenario direproduksi dulu pada repo sementara, lalu diperbaiki bersama tes regresinya.

- [x] `REF-P0.07` **Kritis · Discard versi lama.** Di [discard seluruh file](crates/gitok-core/src/discard.rs), pastikan isi file dan versi staging masih sama dengan yang disetujui. Jika file diedit setelah dialog dibuka, hentikan aksi, pertahankan edit terbaru, dan tampilkan ulang diff. Tambahkan tes untuk Discard dan Discard All serta pembanding [discard per hunk](crates/gitok-core/src/hunk.rs). **Selesai** di `b59a2a3`: tes `edits_made_after_it_was_shown_are_never_discarded` dan `a_part_that_changed_meanwhile_is_left_alone`.
- [x] `REF-P0.08` **Tinggi · Discard gagal sebagian.** Tambahkan tes di [parts.rs](crates/gitok-core/tests/parts.rs) ketika pemindahan pertama ke Trash berhasil dan yang kedua gagal. Periksa hambatan sebelum mengubah file, hentikan langkah yang tersisa saat gagal, dan laporkan file yang sudah dipindahkan, gagal, serta belum disentuh. Muat ulang status dari disk. **Selesai 26 Desember 2026**: empat tes baru di [parts.rs](crates/gitok-core/tests/parts.rs). Folder terkunci, Git lain yang sedang bekerja, dan Trash yang tidak tersedia kini diketahui sebelum file pertama disentuh. Bila gagal di tengah jalan, pesannya menyebut file yang sudah dipindahkan, gagal, dan belum disentuh.
- [x] `REF-P0.09` **Menutup aplikasi.** Uji tutup jendela terakhir dan Quit saat commit, hook, atau Push All berlangsung. Tampilkan operasi aktif, hentikan penerimaan tugas baru saat keluar, dan tawarkan menunggu atau kembali ke aplikasi. Pastikan tugas tidak dijalankan dua kali. **Selesai 26 Desember 2026**: dicoba di aplikasi sungguhan di macOS lewat tombol tutup, menu Quit, dan permintaan yang sama dengan Quit di Dock. Selama Push All berjalan, dialog menyebut yang sedang dikerjakan. **Wait and quit** mengirim ketiga repo lalu keluar sendiri, dan **Keep Gitok open** membatalkan niat keluar. Bila ada yang gagal, seperti hook commit yang menolak, aplikasinya tetap terbuka supaya alasannya terbaca. Logout dan mematikan Mac memakai jalur yang sama dengan Dock, tetapi belum dicoba langsung.
- [x] `REF-P0.10` **Operasi dari luar Gitok.** Satukan deteksi merge, rebase, cherry-pick, dan revert yang dimulai di terminal atau editor. Periksa ulang sebelum aksi yang mengubah repo, termasuk sesudah konflik selesai tetapi operasi Git belum berakhir. Tampilkan langkah yang masih perlu dilakukan. **Selesai 26 Desember 2026**: satu deteksi di [ongoing.rs](crates/gitok-core/src/ongoing.rs), termasuk untuk `git am` dan saat konfliknya sudah selesai. Diperiksa lagi tepat sebelum bertindak, dan perintah berikutnya tampil di atas daftar perubahan. [Tesnya](crates/gitok-core/tests/ongoing.rs) memulai setiap operasi dari luar Gitok.
- [x] `REF-P0.11` **Pembatalan dan batas waktu.** Bedakan tugas yang masih mengantre dari proses Git yang sudah berjalan. Batalkan langkah lanjutan yang bergantung padanya. Untuk proses aktif, tawarkan pembatalan jika aman dan baca ulang keadaan Git sebelum menyarankan percobaan ulang. **Selesai 26 Desember 2026**: terbukti lewat [tests/interrupted.rs](crates/gitok-core/tests/interrupted.rs) dan aplikasi sungguhan di macOS. Push yang dibatalkan benar-benar berhenti di ketiga OS. Fetch dan pull sebelum file berubah juga bisa dibatalkan. Commit hanya bisa dibatalkan di macOS dan Linux, beserta hook yang mengabaikan permintaan berhenti. Tidak ada batas waktu otomatis, lihat [keputusan 6](docs/keputusan.md).
- [x] `REF-P0.12` **Setelah aplikasi berhenti mendadak.** Buka kembali repo uji setelah proses terputus. Periksa HEAD, staging, working tree, dan status operasi sebelum menerima aksi baru. Jangan mengulang commit atau push secara otomatis. Uji pemulihan sesi lengkap di `ENG-04`. **Selesai 26 Desember 2026**: [tesnya](crates/gitok-core/tests/interrupted.rs) mematikan Gitok di tengah commit, push, dan discard, lalu membuka reponya lagi. Tidak ada yang diulang otomatis. Satu bug berbahaya ditemukan dan diperbaiki: bila Gitok mati saat mengirim daftar file ke Git, nama terakhir bisa terpotong menjadi nama folder, dan seluruh isi folder itu ikut dibuang. File kunci yang tertinggal kini disebutkan, tetapi tidak dihapus. Tes yang mematikan Gitok berjalan di macOS dan Linux, belum di Windows.

#### Antrean dan target operasi

- [x] `REF-P0.13` Tambahkan tes untuk antrean per repo, urutan eksekusi, dan pembatalan langkah yang bergantung pada operasi yang gagal. Jika stage gagal, commit yang menunggunya harus batal. **Selesai 26 Desember 2026**: [tes antrean](crates/gitok-app/src/app/queue/tests.rs) memeriksa urutan, repo yang berjalan bersamaan, dan pembatalan. Satu tes memakai repo sungguhan: stage gagal karena masih ada penanda bentrok, dan commit yang menunggunya tidak jadi.
- [x] `REF-P0.14` Pusatkan aturan operasi yang boleh berjalan bersamaan di [operations.rs](crates/gitok-app/src/app/operations.rs). Pakai aturan yang sama saat menentukan status tombol dan saat menerima atau menjalankan aksi. Pertahankan paralelisme untuk repo independen. **Selesai 26 Desember 2026**: aturannya ada di `Kind::excludes` di [queue.rs](crates/gitok-app/src/app/queue.rs) dan di [rules.rs](crates/gitok-app/src/app/rules.rs). Tombol, pintasan, dan eksekusi memanggil fungsi yang sama. Tabel lengkapnya diperiksa di [tes antrean](crates/gitok-app/src/app/queue/tests.rs) dan [tes aturan](crates/gitok-app/src/app/rules/tests.rs).
- [x] `REF-P0.15` Uji Sync saat pull berhasil, gagal, atau menghasilkan konflik. Push hanya berjalan setelah pull berhasil pada branch yang dimaksud. **Selesai 26 Desember 2026**: tes `sync_stops_before_pushing_when_the_pull_does_not_finish` memakai remote lokal: pull berhasil, pull gagal, bentrok, dan branch yang berpindah di antara pull dan push. Push hanya terjadi pada yang pertama.
- [x] `REF-P0.16` Uji Push All dengan submodule bertingkat. Proses submodule terdalam lebih dulu, hentikan antrean saat gagal, dan tampilkan repo yang tersisa. **Selesai 26 Desember 2026**: urutan submodule bertingkat diperiksa di [tests/remotes.rs](crates/gitok-core/tests/remotes.rs), dan berhenti saat gagal di [tes antrean](crates/gitok-app/src/app/queue/tests.rs). Di aplikasi, repo yang belum terkirim disebutkan, dan ada tombol **Stop**.
- [x] `REF-P0.17` Simpan target Push All per repo beserta branch dan commit yang dipilih. Jika target berubah saat menunggu, hentikan dan beri tahu pengguna. Uji perpindahan branch lewat Gitok maupun dari terminal. **Selesai 26 Desember 2026**: branch dan commit dicatat saat tombol ditekan, lalu dicocokkan tepat sebelum push. Tes `push_all_stops_when_a_waiting_repository_changes` memindahkan branch lewat Gitok dan dari terminal. Bila berbeda, tidak ada yang dikirim. Sela antara pemeriksaan dan `git push` tinggal hitungan milidetik; push tetap memakai konfigurasi remote pengguna, jadi commit-nya tidak disebut satu per satu.

**Risiko yang sudah ditutup.** Dulu antrean Push All hanya menyimpan path, sedangkan [push](crates/gitok-core/src/remote.rs) membaca branch aktif saat eksekusi. Berpindah branch saat repo menunggu giliran bisa mengirim branch yang salah. Sekarang push menolak bila branch atau commit-nya berbeda dari pilihan awal.

### REF-P1: Pisahkan tanggung jawab dan satukan validasi

- [x] `REF-P1.01` Pertahankan satu implementasi aturan Git. Tempatkan kode khusus OS di batas proses dan filesystem atau integrasi native aplikasi. Gunakan fungsi kecil per kemampuan dan dependensi Cargo per target. Hindari satu interface besar untuk seluruh OS. **Selesai 26 Desember 2026**: di core, kode khusus OS hanya ada di [paths.rs](crates/gitok-core/src/paths.rs) dan [environment.rs](crates/gitok-core/src/environment.rs). Di aplikasi, jendela, pintasan, permintaan keluar, dan Trash masing-masing punya satu modul kecil, tanpa interface bersama. Kompilasi dan tesnya lulus di macOS, Windows, dan Linux lewat [CI](https://github.com/srctool/gitok/actions/runs/51889407301). Satu bug ikut diperbaiki: worktree baru dengan branch `fitur` ditolak bila sudah ada `fitur/baru`.
- [x] `REF-P1.02` Pusatkan pemetaan shortcut, label menu, dan petunjuk tombol agar memakai aksi serta validasi yang sama. Pisahkan pengaturan jendela macOS di [main.rs](crates/gitok-app/src/main.rs) dan ruang tombol jendela di [sidebar](crates/gitok-app/src/app/repositories.rs) dari tata letak umum. **Selesai 26 Desember 2026**: [shortcuts.rs](crates/gitok-app/src/platform/shortcuts.rs) menjadi satu-satunya sumber pintasan, menu, dan petunjuk tombol. Tesnya memeriksa sebutan tombol di setiap OS. Commit kini juga bisa lewat ⌘⏎ atau Ctrl+Enter, dan dicoba di aplikasi sungguhan di macOS. Bentuk jendela ada di [window.rs](crates/gitok-app/src/platform/window.rs). Judul transparan kini hanya dipakai di macOS, karena di Windows tombol tutup dan kecilkan ikut hilang. Hasilnya di layar Windows dan Linux belum dilihat langsung, lihat `REF-P2.01`.
- [x] `REF-P1.03` Ekstrak `OperationQueue` dari [Gitok](crates/gitok-app/src/app.rs). Pisahkan perubahan status antrean dari efek UI di `finish()`, seperti mengosongkan input, menampilkan error, dan memuat ulang workspace. Uji antrean tanpa membuka jendela GPUI. **Selesai 26 Desember 2026**: [queue.rs](crates/gitok-app/src/app/queue.rs) tidak mengenal GPUI, dan seluruh tesnya berjalan tanpa jendela. Input, pesan galat, dan pemuatan ulang diurus [operations.rs](crates/gitok-app/src/app/operations.rs).
- [x] `REF-P1.04` Pisahkan state workspace dan navigasi. Tetapkan pemilik untuk pemilihan repo, tab, daftar, diff, dan detail commit. Pastikan hasil pemuatan lama tidak menimpa repo atau tab yang baru dipilih. **Selesai 26 Desember 2026**: [project.rs](crates/gitok-app/src/app/project.rs) memiliki isi proyek, dan [navigation.rs](crates/gitok-app/src/app/navigation.rs) memiliki repo, tab, daftar, diff, dan detail commit. Pembacaan disimpan bersama tempat hasilnya, jadi keduanya dibuang sekaligus saat berpindah. Dicoba di macOS dengan salinan aplikasi yang menjalankan skenarionya sendiri dan Git yang diperlambat: riwayat, diff, dan worktree yang terlambat tidak muncul di repo atau tab lain. Tanpa perlindungan ini, skenario yang sama gagal. Skripnya sementara dan belum menjadi tes tetap; yang tetap hanya tes perpindahan di navigation.rs.
- [x] `REF-P1.05` Pertahankan draft commit per repo saat berpindah antara induk dan submodule. Pastikan hanya draft yang berhasil di-commit yang dibersihkan. **Selesai 26 Desember 2026**: diurus [drafts.rs](crates/gitok-app/src/app/drafts.rs). Dicoba dengan skrip yang sama: draft tetap di reponya saat berpindah, dan bertahan saat hook menolak atau commit dibatalkan. Setelah berhasil, hanya pesan yang di-commit yang dikosongkan. Draft belum bertahan setelah aplikasi ditutup, lihat `ENG-04`.
- [x] `REF-P1.06` Satukan validasi pembuatan [worktree](crates/gitok-app/src/app/worktrees.rs), Commit, dan Push All per aksi. Tombol, pintasan keyboard, dan eksekusi harus memakai aturan yang sama. Uji alasan penolakan untuk setiap kondisi. **Selesai 26 Desember 2026**: alasan penolakan ada di [rules.rs](crates/gitok-app/src/app/rules.rs), dan [tesnya](crates/gitok-app/src/app/rules/tests.rs) memeriksa setiap kondisi. Tombol, pintasan, Push All, dan penerimaan tindakan memanggil fungsi yang sama. Pintasan yang ditolak menampilkan alasan yang sama dengan petunjuk tombolnya.

### REF-P2: Rapikan UI dan batas akses

- [ ] `REF-P2.01` Uji title bar, menu, dialog folder, fokus, font cadangan, karakter Unicode, dan ukuran panel pada skala 100%, 125%, 150%, serta 200% sesuai dukungan OS. Pastikan jendela dapat dipindah dan tombol sistem tetap bisa dipakai. **Belum selesai**: di macOS, menu, pintasan, dan judul panjang sudah dicoba. Huruf Arab, Jepang, Tionghoa, dan emoji tampil dengan font cadangan. Satu bug diperbaiki: judul commit terjepit menjadi satu huruf per baris bila puluhan branch menunjuk ke sana. Di Windows dan Linux, CI hanya membuktikan jendelanya tergambar. Tombol sistem, memindahkan jendela, dialog folder, dan skala layar di sana belum dilihat langsung.
- [x] `REF-P2.02` Tinjau pola input, tombol, daftar, dan scrollbar pada Branches, Stashes, dan Worktrees. Ekstrak ke [components](crates/gitok-app/src/components.rs) hanya jika perilakunya sama. **Selesai 26 Desember 2026**: daftar bergulir, baris, judul kelompok, dan kotak isian dengan tombolnya kini satu versi di [components.rs](crates/gitok-app/src/components.rs), dipakai juga oleh Changes dan History. Sidebar tetap terpisah karena susunannya berbeda. Tooltip di History dan Worktrees kini mengikuti isi barisnya, seperti di Changes. Kelima tab sudah dilihat di macOS sesudahnya.
- [x] `REF-P2.03` Kurangi field `pub(crate)` yang dapat diubah langsung. Sediakan fungsi terfokus untuk perpindahan repo, perubahan halaman, dan pengelolaan antrean. **Selesai 26 Desember 2026**: isi `Gitok` hanya terlihat oleh modul di bawah `app`. Repo, tab, dan isinya hanya bisa diubah lewat fungsi di [navigation.rs](crates/gitok-app/src/app/navigation.rs), dan antrean lewat [queue.rs](crates/gitok-app/src/app/queue.rs). Skenario perpindahan dari `REF-P1.04` lulus lagi sesudahnya.
- [x] `REF-P2.04` Kelompokkan modul sesuai tanggung jawab setelah pemilik state jelas. Pertahankan enum `Action`, Git CLI, dan komponen yang sudah sederhana. Tambahkan abstraksi hanya jika ada kebutuhan konkret. **Selesai 26 Desember 2026**: [app](crates/gitok-app/src/app) berisi semua yang mengenal keadaan aplikasi, dan [platform](crates/gitok-app/src/platform) berisi yang berbeda di setiap OS. `Action` dan pemanggilan Git CLI tidak berubah.

### REF-P3: Dokumentasi dan pemeriksaan akhir

- [x] `REF-P3.01` Dokumentasikan batas kedua crate, kepemilikan state, aturan antrean, serta cara menambah operasi beserta tesnya. **Selesai 26 Desember 2026**: ada di [arsitektur](docs/arsitektur.md).
- [x] `REF-P3.02` Jalankan seluruh pemeriksaan berikut dari root workspace dan pastikan semuanya lulus. **Selesai 26 Desember 2026**: keempatnya lulus di macOS. `--all-features` hanya memeriksa varian production, jadi varian Dev diperiksa sekali lagi tanpa fitur itu, juga di CI.

  ```sh
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
  cargo test --workspace --locked
  cargo test -p gitok-app --features production --test channel --locked
  ```

- [x] `REF-P3.03` Jalankan pemeriksaan di atas pada runner native tiap OS. Gunakan repo sementara dengan submodule dan worktree untuk menguji perpindahan repo saat operasi berjalan, draft commit, partial staging, Sync, Push All, Trash, dan pemulihan setelah gagal. **Selesai 26 Desember 2026**: [21 skenario](crates/gitok-app/src/app/flows.rs) dijalankan di aplikasi sungguhan lewat [CI](https://github.com/srctool/gitok/actions/runs/51895423043), dengan Git yang bisa diperlambat. Semuanya lulus di macOS, Linux X11, dan Linux Wayland. Di Windows 20 lulus dan satu dilewati, karena commit yang sudah berjalan memang belum bisa dibatalkan di sana.
- [x] `REF-P3.04` Simpan hasil per target secara terpisah untuk kompilasi, tes, peluncuran GUI, dan integrasi OS. Tandai yang belum diuji secara eksplisit. Sebelum menutup REF-P3, pastikan build aplikasi, tes inti, dan alur buka repo → diff → stage → commit berhasil secara native di ketiga OS. **Selesai 26 Desember 2026**: hasilnya di tabel berikut, dari [CI](https://github.com/srctool/gitok/actions/runs/51909520301). Yang belum diuji ditandai.

  | Target | Kompilasi | Tes | Buka jendela | Alur buka repo → diff → stage → commit | Integrasi OS |
  | --- | --- | --- | --- | --- | --- |
  | macOS 15, Apple Silicon | Lulus | Lulus | Lulus | Lulus | Trash, menu, pintasan, dan Quit lulus. Font cadangan dilihat langsung |
  | macOS, Intel | Lulus | **Belum** | **Belum** | **Belum** | **Belum** |
  | Windows Server 2025, x64 | Lulus | Lulus | Lulus, perender perangkat lunak | Lulus | Recycle Bin lulus. Title bar, dialog folder, skala layar, dan drive jaringan **belum** |
  | Ubuntu 24.04, x64, X11 | Lulus | Lulus | Lulus, perender perangkat lunak | Lulus | Trash lulus. Title bar, dialog folder, dan skala layar **belum** |
  | Ubuntu 24.04, x64, Wayland | Lulus | Lulus | Lulus, perender perangkat lunak | Lulus | Sama seperti X11 |

  Yang belum dilihat langsung di Windows dan Linux tetap terbuka di `REF-P2.01`.

## Tahap 2: Pengembangan fitur

Utamakan aplikasi native yang responsif, pengelolaan banyak repo, dan penggunaan agent secara opsional. Tambahkan pengaturan saat fitur terkait tersedia.

### FEAT-01: Settings dan Auto Commit

**Prasyarat**: Seluruh checklist `REF-P0` hingga `REF-P3` selesai. Dimulai lebih awal atas persetujuan pemilik proyek, selagi `REF-P2.01` masih terbuka.

Tambahkan tombol **Auto Commit** di samping **Commit** pada tab Changes. Satu klik menyusun pesan dan mengisinya ke kotak pesan repo terpilih, seperti *Generate Commit Message* di VS Code. Pengguna memeriksa pesannya, lalu menekan **Commit** sendiri. Auto Commit tidak menjalankan stage, commit, atau push.

> **Diubah 26 Desember 2026.** Rancangan awalnya langsung membuat commit. Pemilik proyek meminta perilaku di atas, jadi tugas yang mengandalkan commit langsung disesuaikan dan diuji ulang.

#### Pengaturan agent

- [x] `FEAT-01.01` Tambahkan **Settings → Agent** dan simpan pilihan antar-sesi. Untuk versi pertama, sediakan empat pilihan berikut. **Selesai 26 Desember 2026**: halaman **Settings** dibuka dari tombol gerigi, menu, atau ⌘, / Ctrl+,. Bawaannya **No AI**. Pilihan yang gagal disimpan tidak berlaku, dan alasannya ditampilkan. Setiap pilihan digambar oleh [skenario alur](crates/gitok-app/src/app/flows.rs) di ketiga OS dan dilihat langsung di macOS.

  | Pilihan | Cara membuat pesan commit |
  | --- | --- |
  | Tanpa AI (default) | Gitok merangkum perubahan secara lokal tanpa memanggil agent atau layanan jaringan. |
  | Claude | Claude membuat pesan berdasarkan perubahan yang akan di-commit. |
  | OpenCode | OpenCode membuat pesan dari konteks yang sama. |
  | Hermes | Hermes membuat pesan dari konteks yang sama. |

- [x] `FEAT-01.02` Tampilkan mode aktif dan cakupan perubahan sebelum tombol ditekan. Saat AI dipilih, jelaskan bahwa diff akan diteruskan ke agent tersebut. **Selesai 26 Desember 2026**: baris di bawah kotak pesan menyebut cakupan dan penulisnya, dan bila memakai agent, bahwa diff dikirim ke sana. Bila Auto Commit tidak bisa dipakai, baris yang sama menyebut alasannya. Dilihat langsung di macOS sampai lebar jendela terkecil, pada mode terang dan gelap.
- [x] `FEAT-01.03` Simpan pengaturan di lokasi konfigurasi pengguna sesuai OS, terpisah untuk kanal Dev dan production. Uji pemanggilan agent dari aplikasi desktop pada tiap OS, termasuk path dengan spasi dan agent yang belum terpasang. Mode lokal harus selalu tersedia. **Selesai 26 Desember 2026**: letaknya diatur di [folders.rs](crates/gitok-app/src/platform/folders.rs), dan tesnya memeriksa kedua kanal di ketiga OS. Aplikasi sungguhan memanggil agent tiruan di setiap OS lewat [skenario alur](crates/gitok-app/src/app/flows.rs). Folder berspasi dan agent yang tidak ada diperiksa di [tests/agents.rs](crates/gitok-core/tests/agents.rs). Agent sungguhan baru dicoba di macOS.

#### Cakupan perubahan

Aturan awal berikut menjaga pilihan staging pengguna, termasuk ketika hanya sebagian perubahan dalam satu file yang dipilih.

| Kondisi repo terpilih | Perilaku Auto Commit |
| --- | --- |
| Ada perubahan staged | Jelaskan hanya isi staging yang sudah dipilih pengguna. Jangan menyebut hunk lain, termasuk dari file yang sama. |
| Staging kosong | Jelaskan perubahan file tracked, termasuk modifikasi dan penghapusan, tanpa file untracked atau ignored. Pengguna men-stage sendiri sebelum commit. |
| Hanya ada file untracked atau tidak ada perubahan | Nonaktifkan tombol dan tampilkan alasannya. |
| Ada konflik, merge belum selesai, atau operasi yang bertabrakan | Tolak Auto Commit dan tampilkan alasannya. |
| Repo memiliki submodule | Tetap di repo terpilih. Pointer submodule hanya disebut bila sudah di-stage. |

#### Pembuatan pesan dan eksekusi

- [x] `FEAT-01.04` Ambil daftar file, jenis perubahan, dan diff dari perubahan yang akan dijelaskan. Gunakan konteks yang sama untuk pesan lokal dan agent. **Selesai 26 Desember 2026**: [proposal.rs](crates/gitok-core/src/proposal.rs) menghitung isinya sekali, lalu pesan dan diff untuk agent memakai hasil yang sama. Tes `only_what_is_staged_is_described` memastikan bagian lain dari file yang sama tidak ikut. CI Linux kemudian menemukan bahwa file yang diubah pada detik yang sama dengan commit terakhir bisa terlewat di pesannya. Sudah diperbaiki, dengan tes `an_edit_right_after_the_last_commit_is_included`.
- [x] `FEAT-01.05` **Tanpa AI**: Buat pesan sederhana dan konsisten dari jenis perubahan serta nama file. Contoh untuk satu file adalah `Update src/history.rs`. Untuk banyak file, gunakan ringkasan seperti `Update 3 files, delete 1 file` dan rincian path di badan pesan. Hindari menebak tujuan perubahan. **Selesai 26 Desember 2026**: contohnya `Update src/history.rs` dan `Update 3 files, delete 1 file` dengan rincian di badan pesan. Diperiksa di [tests/proposals.rs](crates/gitok-core/tests/proposals.rs).
- [x] `FEAT-01.06` **Dengan AI**: Minta agent terpilih merangkum perubahan sesuai konteks. Batasi input pada diff yang relevan, tangani file biner dan diff besar, dan minta keluaran berupa teks pesan saja. Gitok tetap menjalankan operasi Git. Agent tidak perlu mengedit file atau menjalankan perintah Git. **Selesai 26 Desember 2026**: agent berjalan di folder kosong dengan semua alat dimatikan, lihat [keputusan 8](docs/keputusan.md). Diff dibatasi 64 KB dan 8 KB per file, dan isi file biner tidak ikut. Claude dan Hermes sungguhan mengabaikan perintah yang diselipkan di dalam diff.
- [x] `FEAT-01.07` Jalankan proses di latar belakang melalui antrean Tahap 1. Cegah klik ganda dan jangan menghilangkan tulisan pengguna. Pesan harus masuk ke repo asalnya walau pengguna sudah berpindah. **Selesai 26 Desember 2026**: pesan ditulis di jalur antrean tersendiri, jadi stage tetap bisa dipakai. Yang diganti bisa dikembalikan dengan Undo. Bila kotaknya berubah selagi agent menulis, tulisan pengguna yang dipertahankan. Semuanya dijalankan [skenario alur](crates/gitok-app/src/app/flows.rs) di aplikasi sungguhan.
- [x] `FEAT-01.08` Jika agent tidak tersedia, gagal, melewati batas waktu, atau memberi pesan kosong, biarkan kotak pesan apa adanya. Tawarkan **Coba lagi** atau **Gunakan pesan tanpa AI**. Jangan beralih mode secara diam-diam. **Selesai 26 Desember 2026**: keempat keadaan itu diperiksa di [tests/agents.rs](crates/gitok-core/tests/agents.rs). Tombol **Try again** dan **Use a message without AI** muncul bersama alasannya, dan [skenario alur](crates/gitok-app/src/app/flows.rs) memastikan isi kotaknya tidak berubah sebelum pengguna memilih.
- [x] `FEAT-01.09` **Repo hanya dibaca.** Menyusun pesan, membatalkannya, atau kegagalan agent tidak mengubah staging, edit lokal, maupun riwayat. **Selesai 26 Desember 2026**: [tests/proposals.rs](crates/gitok-core/tests/proposals.rs) membandingkan area stage, folder kerja, dan riwayat sebelum dan sesudah pesannya disusun. Jalur commit kedua yang dulu dipakai Auto Commit sudah dihapus.
- [x] `FEAT-01.10` Commit dengan pesan itu memakai tombol Commit yang ada, jadi hook dan signing Git tetap berlaku. Setelah berhasil, kosongkan kotaknya dan perbarui Changes serta History. **Selesai 26 Desember 2026**: hook dan signing diperiksa di [tests/launch.rs](crates/gitok-core/tests/launch.rs) serta [tests/changes.rs](crates/gitok-core/tests/changes.rs), termasuk hook yang menolak, mengubah isi, atau menambah pesan. Skenario `the user commits with that message` menjalankannya dari klik Auto Commit sampai commit.

#### Kriteria selesai

- [x] `FEAT-01.11` Uji mode tanpa AI secara offline untuk satu file, banyak file, penghapusan, rename yang sudah di-stage, dan campuran tracked serta untracked. Pastikan tidak ada agent yang dipanggil. **Selesai 26 Desember 2026**: semuanya ada di [tests/proposals.rs](crates/gitok-core/tests/proposals.rs), hanya memakai repo lokal. Di aplikasi, [skenario alur](crates/gitok-app/src/app/flows.rs) memasang agent tiruan dan memastikan ia tidak pernah dipanggil.
- [ ] `FEAT-01.12` Uji setiap pilihan agent dengan respons simulasi, termasuk respons kosong, gagal, dan timeout. Verifikasi integrasi nyata untuk Claude, OpenCode, dan Hermes sebelum rilis. **Belum selesai**: respons simulasi untuk ketiga agent lulus di ketiga OS, termasuk kosong, gagal, dan melewati batas waktu. Claude dan Hermes sungguhan menulis pesan yang benar di macOS, masing-masing dalam 6 dan 14 detik. OpenCode belum terbukti: di komputer uji, model yang dipilihnya meminta API key yang belum diisi. Ulangi dengan [perintah ini](docs/pengembangan.md#agent-sungguhan) setelah OpenCode bisa dipakai di terminal.
- [x] `FEAT-01.13` Uji partial staging, perubahan staging selama generasi, konflik, klik ganda, tulisan pengguna yang berubah, dan perpindahan repo. **Selesai 26 Desember 2026**: partial staging dan konflik ada di [tests/proposals.rs](crates/gitok-core/tests/proposals.rs). Sisanya dijalankan di aplikasi sungguhan lewat [skenario alur](crates/gitok-app/src/app/flows.rs).
- [x] `FEAT-01.14` Pastikan tidak ada commit, staging, atau tulisan yang hilang bila agent gagal atau dibatalkan, dan bila cakupannya berubah dari terminal sesudah tombolnya digambar. **Selesai 26 Desember 2026**: kegagalan dan pembatalan dijalankan [skenario alur](crates/gitok-app/src/app/flows.rs). Cakupan yang berubah ditolak sebelum ada yang dikirim ke agent (tes `auto_commit_only_reads_the_changes_that_were_shown`).
- [x] `FEAT-01.15` Pastikan pilihan agent tersimpan setelah aplikasi dibuka ulang, Commit manual tetap berfungsi, dan Auto Commit tidak menjalankan commit atau push. **Selesai 26 Desember 2026**: pilihan agent bertahan setelah aplikasi dibuka ulang di macOS, dan pembacaannya dari file diperiksa di ketiga OS. [skenario alur](crates/gitok-app/src/app/flows.rs) memastikan Commit manual tetap berfungsi, dan HEAD tidak berpindah sampai tombol itu ditekan.

### FEAT-02: Auto Refresh dan Auto Fetch

- [x] `FEAT-02.01` Perbarui status, diff, dan riwayat ketika file atau referensi Git berubah dari luar Gitok. Gabungkan perubahan beruntun agar pemindaian tidak berlebihan. Pertahankan pilihan file, posisi baca, dan draft. **Selesai 26 Desember 2026**: [watch.rs](crates/gitok-core/src/watch.rs) mendengarkan sistem operasi, bukan memeriksa berkala, dan mengabaikan file yang diabaikan Git. [tests/watching.rs](crates/gitok-core/tests/watching.rs) mengubah file, branch, submodule, dan worktree dari luar. Di aplikasi, [skenario alur](crates/gitok-app/src/app/flows.rs) memastikan diff yang terbuka diperbarui, draft tetap ada, dan commit dari terminal tidak menggeser riwayat yang sedang dibaca. Semuanya lulus di ketiga OS ([CI](https://github.com/srctool/gitok/actions/runs/51927083058)). Pada proyek 20.000 file di Mac Apple silicon, menulis 38.700 file build yang diabaikan tidak membuat jendela digambar ulang, dan jeda terpanjang saat ada perubahan 6,1 ms.
- [x] `FEAT-02.02` Sediakan Auto Fetch opsional dengan interval di **Settings → General**. Hindari operasi yang tumpang tindih dan tangani kondisi offline tanpa mengganggu pekerjaan lokal. **Selesai 26 Desember 2026**: **Auto Fetch** mati sampai dinyalakan, lalu berjalan setiap 5, 15, atau 60 menit. Repo diambil satu per satu tanpa meminta kata sandi ([tests/remotes.rs](crates/gitok-core/tests/remotes.rs)). [Skenario alur](crates/gitok-app/src/app/flows.rs) memastikan stage tetap berjalan selama itu, push didahulukan, dan remote yang tidak terjangkau hanya disebut di petunjuk tombol **Fetch**. Lulus di ketiga OS ([CI](https://github.com/srctool/gitok/actions/runs/51927083058)). Pengaturannya dilihat langsung di macOS pada kedua tema.

### FEAT-03: Recent Repositories dan akses proyek

- [x] `FEAT-03.01` Tampilkan repo terakhir dan favorit. Sediakan opsi membuka kembali workspace terakhir saat Gitok dijalankan. Tangani folder yang berpindah atau hilang. **Selesai 26 Desember 2026**: Halaman **Projects** memuat favorit dan 15 proyek terakhir ([projects.rs](crates/gitok-app/src/projects.rs)). Proyek terakhir dibuka kembali saat Gitok dijalankan, kecuali **Settings → Start with** diubah ke **Project list**. Folder yang hilang tetap di daftar dengan tombol **Locate**. [Skenario alur](crates/gitok-app/src/app/flows.rs) memastikan urutan, favorit, dan folder yang dipindahkan. Lulus di ketiga OS ([CI](https://github.com/srctool/gitok/actions/runs/51929712680)). Tampilannya dilihat langsung di macOS pada kedua tema.
- [x] `FEAT-03.02` Dukung drag and drop folder serta aksi membuka repo di pengelola file bawaan (Finder, File Explorer, atau pengelola file Linux), terminal, dan editor. Simpan pilihan terminal dan editor di Settings. **Selesai 26 Desember 2026**: Implementasi di `f33ac2f`. Di [CI Windows dan Linux](https://github.com/srctool/gitok/actions/runs/51933712340), seretan file membuka proyek yang tepat dan terminal serta editor tiruan menerima folder repo terpilih. Build macOS di CI dibatalkan. Di Mac lokal, [tes alur](crates/gitok-app/src/app/flows.rs) untuk seretan file, subfolder, dan folder yang hilang lulus, begitu juga [tes penyimpanan pilihan](crates/gitok-app/src/settings.rs). Membuka Finder, Terminal, dan editor sungguhan di Mac belum diuji dalam putaran ini.
- [x] `FEAT-03.03` Sediakan pemilih proyek di [sidebar](crates/gitok-app/src/app/repositories.rs) untuk berpindah antarproyek dalam satu jendela. Tetapkan apakah membuka folder baru mengganti proyek aktif, menambahkannya ke daftar, atau membuka jendela baru (`FEAT-34`). Pertahankan draft dan pilihan repo tiap proyek, dan pastikan operasi yang masih berjalan tetap terlihat serta tidak salah sasaran saat berpindah. **Selesai 26 Desember 2026**: Klik nama proyek di kiri bawah untuk berpindah. Folder baru mengganti proyek aktif di jendela yang sama dan masuk ke **Projects**. Pilihan submodule tiap proyek dan draf tiap repo bertahan selama jendela terbuka. Sidebar menampilkan operasi proyek lain. [Tes alur di macOS](crates/gitok-app/src/app/flows.rs) membuka kembali proyek lewat subfolder, berpindah saat commit berlangsung, dan memeriksa bahwa **Push all again** tidak mengirim commit proyek lain. [Tes antrean](crates/gitok-app/src/app/queue/tests.rs) memastikan pembacaan proyek lain tidak mengaktifkan tombol dengan status lama. Perubahan ini belum diuji di Windows dan Linux.

### FEAT-04: Command Palette dan pencarian

- [x] `FEAT-04.01` Buka Command Palette dengan `⌘K` di macOS atau `Ctrl+K` di Windows dan Linux. Tampilkan aksi sesuai konteks, pintasan keyboard, dan alasan jika aksi tidak tersedia. Gunakan validasi yang sama dengan tombol. **Selesai 26 Desember 2026**: [Command Palette](crates/gitok-app/src/app/palette.rs) bisa dibuka lewat pintasan, menu **File**, atau kaca pembesar di sidebar. Pilihannya mengikuti repo dan tab aktif. [Tes GUI macOS](crates/gitok-app/src/app/flows.rs) membuka palet dari draf, memastikan Commit yang belum tersedia tidak memicu aksi lain, mengembalikan fokus dengan Esc, berpindah tab, lalu menjalankan Stage all dan Unstage all lewat antrean biasa.
- [x] `FEAT-04.02` Tambahkan pencarian file dan commit serta notifikasi singkat untuk hasil operasi. **Selesai 26 Desember 2026**: **Find files** membuka diff atau menunjukkan file bersih di pengelola file. **Find commits** mencari pesan dan awalan hash di riwayat HEAD. [Tes pencarian](crates/gitok-core/tests/search.rs) memeriksa nama khusus, file yang diabaikan, teks literal, dan hash. [Tes GUI macOS](crates/gitok-app/src/app/flows.rs) membuka diff serta commit dari hasil terbaru dan memeriksa kabar keberhasilan yang hilang setelah empat detik. Core dan tesnya lulus `cargo check` untuk Windows dan Linux. GUI kedua OS itu belum diuji untuk FEAT-04.

### FEAT-05: Tampilan dan preferensi

- [x] `FEAT-05.01` Tambahkan pilihan tema sistem, terang, atau gelap, ukuran font, dan penyimpanan ukuran panel. **Selesai 26 Desember 2026**: **Settings → Appearance** memuat tiga tema dan tiga ukuran teks. [Tes GUI macOS](crates/gitok-app/src/app/flows.rs) memastikan tema dan ukuran teks langsung berlaku serta lebar sidebar dan daftar file tersimpan setelah diubah. [Tes pengaturan](crates/gitok-app/src/settings.rs) memeriksa pemulihan dan batas lebar panel. Pilihan berlaku untuk semua repo. Tata letak per repo tetap di `UX-10`.
- [x] `FEAT-05.02` Sediakan diff terpadu atau berdampingan serta perbandingan gambar sebelum dan sesudah perubahan. **Selesai 26 Desember 2026**: [Tes GUI macOS](crates/gitok-app/src/app/flows.rs) beralih ke **Side by side**, melakukan stage satu bagian lewat keyboard, kembali ke **Unified**, dan membandingkan dua PNG. [Tes versi file](crates/gitok-core/tests/versions.rs) memeriksa staging, folder kerja, rename, riwayat, stash, symlink, dan file besar. [Tes pratinjau](crates/gitok-app/src/app/diff/images.rs) mencakup PNG, JPEG, GIF, WebP, dan pointer teks. Core dan tesnya lulus `cargo check` untuk Windows dan Linux. GUI kedua OS itu belum diuji untuk FEAT-05.

### FEAT-06: Amend dan Undo Last Commit

- [x] `FEAT-06.01` Izinkan pengguna mengubah pesan atau isi commit terakhir. Tampilkan perubahan yang akan disertakan. **Selesai 26 Desember 2026**: [Dialog Amend](crates/gitok-app/src/app/revision.rs) dari History atau Command Palette menampilkan pesan lengkap, perubahan tambahan di staging, dan daftar file hasil amend. [Tes GUI macOS](crates/gitok-app/src/app/flows.rs) memastikan draf baru dan edit yang belum di-stage tetap utuh. [Tes Git](crates/gitok-core/tests/revision.rs) memeriksa amend pesan saja, perubahan isi, identitas penulis, dan penolakan hook.
- [x] `FEAT-06.02` Batalkan commit terakhir sambil mempertahankan perubahan lokal. Jelaskan dampaknya pada staging dan beri peringatan jika commit sudah dipublikasikan. **Selesai 26 Desember 2026**: [Undo](crates/gitok-core/src/revision.rs) menyimpan hash lama di `ORIG_HEAD` dan mempertahankan index serta folder kerja. Dialog menampilkan isi staging sesudah Undo dan memperingatkan jika commit terjangkau dari ref remote lokal. [Tes Git](crates/gitok-core/tests/revision.rs) mencakup commit pertama, merge, detached HEAD, shallow clone, dan perubahan setelah pratinjau. [Tes antrean](crates/gitok-app/src/app/queue/tests.rs) memeriksa Push All dan Auto Fetch. [Tes GUI macOS](crates/gitok-app/src/app/flows.rs) memeriksa kembalinya pengguna ke Changes beserta draf. Core dan tesnya lulus `cargo check` untuk Windows dan Linux. GUI kedua OS itu belum diuji untuk FEAT-06.

### FEAT-07: Pengelolaan branch

- [x] `FEAT-07.01` Tambahkan rename, delete, dan merge branch. Gunakan kembali alur Publish yang ada dan lindungi branch yang dipakai worktree lain. **Selesai 26 Desember 2026**: Tombol di tiap baris halaman Branches untuk [rename dan delete](crates/gitok-app/src/app/branches.rs), plus merge ke branch aktif; semuanya lewat antrean operasi yang sama dengan Publish. [Core](crates/gitok-core/src/branches.rs) menolak branch remote, branch aktif, dan branch yang dipakai worktree lain; delete memakai `git branch -d` sehingga git menolak branch yang belum tergabung. Merge yang bentrok berhenti di staging dengan pesan yang sudah disiapkan, dan commit biasa menyelesaikannya. [Tes Git](crates/gitok-core/tests/branches.rs) mencakup 8 skenario. [Tes GUI macOS](crates/gitok-app/src/app/flows.rs) mengganti nama, menggabungkan, membatalkan delete lalu menyetujuinya, dan menyelesaikan merge yang bentrok sampai commitnya punya dua induk. Gates lulus: fmt, clippy `-D warnings`, test workspace, dan channel production.
- [x] `FEAT-07.02` Sediakan aksi menyalin nama branch dan hash commit serta checkout commit dengan penjelasan tentang detached HEAD. **Selesai 27 Desember 2026**: Ikon salin di [Branches](crates/gitok-app/src/app/branches.rs) menyalin nama lengkap, termasuk awalan remote. Di [History](crates/gitok-app/src/app/history.rs), klik hash pendek untuk menyalin hash lengkap atau pilih **Check out…** untuk membuka versi itu. Dialog menjelaskan detached HEAD dan cara membuat branch. [Tes GUI macOS](crates/gitok-app/src/app/flows.rs) memeriksa pembatalan, persetujuan, dan kembali ke branch semula. [Tes Git](crates/gitok-core/tests/branches.rs) memeriksa perubahan lokal, file yang diabaikan, HEAD yang berubah, dan perlindungan commit tanpa branch. Sebanyak 252 tes workspace lulus di macOS. Core dan tesnya lulus `cargo check` untuk Windows dan Linux. Isi clipboard sistem dan GUI kedua OS itu belum diuji langsung.

### FEAT-08: Clone, init, dan remote

**Clone dari URL (`FEAT-08.01`).** Di **Projects**, pilih **Clone**, lalu tempel URL HTTPS atau SSH. Klik **Choose folder…** untuk memilih folder tujuan. Jika folder itu kosong, nama subfolder boleh dikosongkan. Untuk membuat subfolder, ketik namanya atau klik **Use repo name** untuk mengambil nama repo tanpa akhiran `.git`. Periksa path lengkap sebelum menekan **Clone**.

Contohnya, untuk `https://github.com/srctool/gitok.git` dan folder induk `~/Development`, Gitok menyarankan `~/Development/gitok`. Jika folder itu sudah berisi file, pertahankan isinya dan minta pengguna memilih lokasi atau nama lain, misalnya `~/Development/gitok-demo`. Setelah clone berhasil, buka repo di lokasi yang dipilih dan tambahkan ke daftar proyek terakhir.

- [x] `FEAT-08.01` Clone dari URL atau inisialisasi repo lokal, lalu buka hasilnya di Gitok. Tangani direktori tujuan yang sudah berisi file. **Selesai 27 Desember 2026**: [create.rs](crates/gitok-core/src/create.rs) menawarkan `clone_repository` dan `init_repository`. Clone menolak URL berisi kredensial, query, atau fragmen tanpa membocorkannya, hanya menulis ke folder kosong atau subfolder baru, dan bisa dibatalkan tanpa menyentuh folder yang sudah ada. Init menolak folder yang sudah repo atau punya `.git`, dan tidak men-stage file yang ada. [Tesnya](crates/gitok-core/tests/create.rs) mencakup 6 skenario. Dialog [setup.rs](crates/gitok-app/src/app/setup.rs) dibuka dari **Clone** dan **Initialize** di **Projects**, menyarankan nama dari URL, dan berjalan di antrean `Kind::Create` yang menunggu semua jalur path tujuan kosong. Setelah Git berhasil, repo dibuka dan masuk daftar proyek. [Skenario alur macOS](crates/gitok-app/src/app/flows.rs) memeriksa init, penolakan folder berisi, clone lambat yang dibatalkan, lalu diulang sampai terbuka. Gates lulus: fmt, clippy `-D warnings`, 261 tes workspace, dan channel production. Core dan tesnya lulus `cargo check` untuk Windows dan Linux. GUI kedua OS itu belum diuji untuk FEAT-08.
- [x] `FEAT-08.02` Tampilkan, tambah, ubah, dan hapus remote dengan konfirmasi yang sesuai. Tambahkan pilihan Git executable dan strategi pull di Settings bila diperlukan. **Selesai 27 Desember 2026**: Tab [Remotes](crates/gitok-app/src/app/remotes.rs) menampilkan alamat fetch dan tujuan push yang berbeda. Ubah alamat dan hapus remote meminta konfirmasi. [Tes Git](crates/gitok-core/tests/remote_config.rs) memeriksa perubahan dari terminal, alamat push terpisah, perlindungan branch lokal, dan strategi pull. [Settings](crates/gitok-app/src/app/preferences.rs) memeriksa [program Git](crates/gitok-core/tests/program.rs) dengan `--version`, menyediakan **Use PATH**, dan menyimpan pilihan untuk Pull dan Sync. [Tes GUI macOS](crates/gitok-app/src/app/flows.rs) memeriksa pembatalan dan persetujuan kedua dialog, pemilihan Git, serta pemulihan PATH. Pengujian GUI terakhir mencatat 91 pemeriksaan lulus tanpa kegagalan. Trash dan Terminal hanya dijalankan di CI, sedangkan pengukuran gerak dilewati karena tidak ada frame yang tergambar. Di macOS, 272 tes workspace, tes kanal production, fmt, dan Clippy lulus. Core dan tesnya lulus `cargo check` untuk Windows dan Linux. GUI kedua OS itu belum diuji langsung.

### FEAT-09: Multi-Repository Workspace

- [x] `FEAT-09.01` Buat, beri nama ulang, dan simpan workspace berisi beberapa repo independen. Tambahkan repo secara manual atau pilih dari hasil pemindaian folder. **Selesai 27 Desember 2026**: [Projects → New workspace…](crates/gitok-app/src/app/workspaces.rs) menerima folder repo dan pilihan dari [hasil pemindaian](crates/gitok-core/src/discovery.rs). [Tes penyimpanan](crates/gitok-app/src/projects.rs) memeriksa pemulihan workspace terakhir, perubahan nama dan anggota, nama ganda, serta perubahan dari jendela lain. [Tes GUI macOS](crates/gitok-app/src/app/flows.rs) memeriksa simpan, ubah nama, batal, dan buka kembali dengan path uji yang diberikan langsung tanpa dialog folder native.
- [x] `FEAT-09.02` Ringkas status tiap repo, termasuk jumlah perubahan dan commit yang perlu diambil atau dikirim. Hindari menghitung submodule yang sama dua kali. **Selesai 27 Desember 2026**: ringkasan tiap repo ada di sidebar [repositories.rs](crates/gitok-app/src/app/repositories.rs), dibuat sekali per pembacaan: jumlah path yang berubah (file yang sebagian di-stage dihitung satu kali), konflik, serta commit masuk dan keluar (`↓N ↑N`), dengan keterangan untuk tanpa upstream atau tanpa remote. [open_many](crates/gitok-core/src/workspace.rs) membaca induk lebih dahulu, sehingga submodule yang juga dipilih sendiri cukup dibaca sekali: [tesnya](crates/gitok-core/tests/workspaces.rs) memeriksa urutan anggota dan keunikannya. [Skenario alur macOS](crates/gitok-app/src/app/flows.rs) memeriksa ringkasan dua repo sekaligus, termasuk file yang sebagian di-stage; 96 pemeriksaan lulus tanpa kegagalan.
- [x] `FEAT-09.03` Perluas Fetch All dan Push All ke workspace. Untuk Auto Commit All, tampilkan preview dan pilihan repo sebelum eksekusi. Laporkan hasil setiap repo secara terpisah. **Selesai 27 Desember 2026**: tombol ikon Push all, Fetch all, dan Auto Commit all ada di sidebar [repositories.rs](crates/gitok-app/src/app/repositories.rs), dengan jumlah dan urutan repo di petunjuknya. Dialog [compose_all.rs](crates/gitok-app/src/app/compose_all.rs) menampilkan repo mana saja yang siap dan membiarkan pilihannya diubah. Hasil tiap repo dilaporkan terpisah, termasuk yang belum terisi atau gagal, di [operations.rs](crates/gitok-app/src/app/operations.rs). Skenario alur macOS di [flows.rs](crates/gitok-app/src/app/flows.rs) memeriksa Push all, Fetch all, dan Auto Commit all sampai kegagalannya; seluruh pemeriksaan lulus tanpa kegagalan.

### FEAT-10: Smart Submodule Sync

- [x] `FEAT-10.01` Tampilkan urutan commit, push, dan pembaruan pointer dari submodule terdalam sampai repo induk. Minta pengguna meninjau branch, remote, dan perubahan sebelum menjalankan rencana. **Checkpoint 27 Desember 2026, selesai**. [Smart Submodule Sync](crates/gitok-app/src/app/submodule_sync.rs) bisa dibuka dari sidebar dan Command Palette. Pratinjau mencakup induk dari repo terpilih dan semua submodule yang sudah diinisialisasi. Pengguna meninjau branch, tujuan push, commit yang akan dikirim, dan perubahan pointer. [Tes Git](crates/gitok-core/tests/submodule_sync.rs) membuktikan hash baru diteruskan sampai induk pada tiga tingkat repo. File lain yang di-stage sebagian tetap utuh.
- [x] `FEAT-10.02` Jika satu langkah gagal atau target berubah, hentikan langkah yang bergantung padanya. Tampilkan langkah yang berhasil dan tersisa. Periksa ulang keadaan repo sebelum melanjutkan. **Checkpoint 27 Desember 2026, selesai**. [Core](crates/gitok-core/src/submodule_sync.rs) memeriksa semua target sebelum mulai dan memeriksa ulang tiap langkah. Dalam [tes GUI macOS](crates/gitok-app/src/app/flows.rs), hook menolak commit induk setelah push anak berhasil. Dialog menampilkan satu dari tiga langkah selesai. **Review remaining steps** membaca ulang repo dan meminta persetujuan untuk dua langkah tersisa. Di macOS, 298 tes workspace (termasuk 14 tes Smart Submodule Sync), tes kanal production, 107 pemeriksaan GUI, fmt dan Clippy lulus. Core dan tesnya lulus `cargo check` untuk Windows dan Linux. GUI kedua OS itu belum diuji langsung.

### FEAT-11: Commit Graph

- [x] `FEAT-11.01` Visualisasikan hubungan antar-commit, branch, tag, dan merge di History. Pastikan jalur grafik tetap konsisten ketika riwayat berikutnya dimuat. **Checkpoint 27 Desember 2026, selesai**. [Grafik](crates/gitok-app/src/app/history/graph.rs) menampilkan branch, tag, dan merge. Pilih **Current branch** atau **All branches**. Panah menggeser tampilan bila ada lebih dari sepuluh jalur. Tes memastikan posisi simpul tetap saat riwayat bertambah dan 13 jalur tetap terpisah. [Tes GUI macOS](crates/gitok-app/src/app/flows.rs) memeriksa branch yang belum digabung.

### FEAT-12: File History dan Blame

- [x] `FEAT-12.01` Telusuri riwayat satu file, termasuk rename, dan buka diff pada commit terpilih. **Checkpoint 27 Desember 2026, selesai**. Buka [File history](crates/gitok-app/src/app/file_history.rs) dari History, Command Palette, atau panel diff. [Tes Git](crates/gitok-core/tests/file_history.rs) mencakup dua kali rename, penghapusan, rename dari branch lain, file yang dibuat saat merge, serta path yang sebelumnya berupa folder. Tes GUI macOS membuka diff dengan nama lama memakai tombol panah.
- [x] `FEAT-12.02` Tampilkan commit dan penulis terakhir per baris dengan navigasi ke detail commit. **Checkpoint 27 Desember 2026, selesai**. [Blame](crates/gitok-core/src/file_history.rs) membaca teks pada commit pilihan, termasuk versi sebelum penghapusan. [Tes Git](crates/gitok-core/tests/file_history.rs) memeriksa penulis sebelum rename, perubahan lokal, nama file khusus, serta file kosong, biner, dan terlalu besar. Di [tes GUI macOS](crates/gitok-app/src/app/flows.rs), Enter membuka detail commit asal baris dan Back mengembalikan revisi pilihan. Untuk FEAT-11 dan FEAT-12, 309 tes workspace, tes kanal production, fmt, dan Clippy lulus. Tes waktu peluncuran program lulus setelah diulang terpisah dari GUI. Putaran terakhir GUI macOS mencatat 109 pemeriksaan lulus tanpa kegagalan. Trash dan Terminal khusus CI, sedangkan pengukuran animasi dilewati karena tidak ada frame gerak yang terekam. Core dan tesnya lulus `cargo check` untuk Windows dan Linux. GUI kedua OS itu belum diuji langsung.

### FEAT-13: AI Code Review

- [ ] `FEAT-13.01` Gunakan agent pilihan pengguna untuk meninjau diff sebelum commit atas permintaan pengguna. Tampilkan temuan beserta file dan baris terkait tanpa mengubah file atau staging.

### FEAT-14: Smart Commit Grouping

- [ ] `FEAT-14.01` Usulkan pengelompokan perubahan berdasarkan konteks beserta pesan untuk setiap commit. Izinkan pengguna meninjau, mengubah, atau menolak usulan sebelum eksekusi.
- [ ] `FEAT-14.02` Pertahankan perubahan di luar pilihan pengguna. Jika proses terhenti, tampilkan commit yang sudah dibuat dan perubahan yang belum diproses.
- [ ] `FEAT-14.03` Tambahkan preferensi bahasa pesan, konvensi commit, instruksi khusus, dan lokasi executable agent sesuai kebutuhan.

### FEAT-15: Conflict Resolver

- [ ] `FEAT-15.01` Tampilkan kedua versi yang berkonflik dan hasil penggabungan. Izinkan pengguna menyunting hasil, meninjau diff, lalu menandai file selesai.

### FEAT-16: Cherry-pick, revert, dan rebase

- [ ] `FEAT-16.01` Tambahkan cherry-pick dan revert dari History dengan preview target. Sediakan rebase interaktif dengan pratinjau urutan commit dan peringatan untuk riwayat yang sudah dipublikasikan.
- [ ] `FEAT-16.02` Tangani konflik, lanjutkan operasi, atau batalkan dengan jelas. Uji setiap alur pada repo sementara.

### FEAT-17: Agent Worktrees

- [ ] `FEAT-17.01` Buat worktree terpisah untuk tugas agent. Tampilkan branch, folder kerja, agent, dan status proses. Minta persetujuan atas ruang lingkup akses sebelum agent dijalankan.
- [ ] `FEAT-17.02` Sediakan cara menghentikan proses, meninjau diff, membuat commit, dan menggabungkan hasil ke branch tujuan. Lindungi pekerjaan yang belum tersimpan saat membersihkan worktree.

## Kualitas interaksi setelah refactoring

**Mulai bersama FEAT-01 setelah REF-P3 lulus.** Uji alur yang paling sering diulang terlebih dahulu, dari memilih repo, membuka diff, melakukan stage, hingga commit. Pengguna harus bisa langsung melanjutkan pekerjaan saat animasi masih berjalan.

### UX-01: Konsistensi visual dan respons tombol

- [x] `UX-01.01` Pakai satu set nilai durasi, kurva, jarak, dan warna status di layer UI. Mulai dari [tema Gitok](crates/gitok-app/themes/gitok.json) dan [komponen bersama](crates/gitok-app/src/components.rs). Sesuaikan angka awal di bawah setelah mencoba build native. **Selesai 26 Desember 2026**: warna, ukuran teks, dan jarak ada di [theme.rs](crates/gitok-app/src/theme.rs), sedangkan durasi dan kurva di [motion.rs](crates/gitok-app/src/motion.rs): 90 ms saat ditunjuk atau dilepas, langsung saat ditekan, dan 130 ms saat pilihan berpindah. Setiap status punya satu nama warna, dan paletnya kini sama dengan Togok. Tes `every_state_can_be_read_in_both_themes` memastikan kontras tulisannya minimal 4,5 di setiap latar.
- [x] `UX-01.02` Bedakan hover, pilihan aktif, fokus keyboard, dan tombol nonaktif di tema terang maupun gelap. Tampilkan fokus segera. Jaga lebar tombol, perataan ikon, dan posisi angka agar label tidak bergeser saat status berubah. **Selesai 26 Desember 2026**: dilihat di macOS pada kedua tema, di semua halaman. Dua bug diperbaiki: cincin fokus menggeser isi 1 px, dan hilang saat mouse berada di atasnya. Tempat cincin itu kini selalu tersedia. Tombol Pull, Push, Publish, Commit, dan Stash menyediakan tempat untuk dua angka, dan semua angka sama lebar. Urutan kekuatan warna biasa, ditunjuk, dipilih, dan ditekan diperiksa oleh tes yang sama.
- [x] `UX-01.03` Pastikan scrollbar tidak menutupi teks, angka, atau tombol di sidebar, semua daftar, diff, dan isi commit. Mulai dari [sidebar](crates/gitok-app/src/app/repositories.rs): jarak kanan barisnya 8 px, sedangkan batang scrollbar menempati sekitar 4-12 px dari tepi yang sama. Uji dengan nama panjang, panel sempit, dan skala 100% hingga 200%. **Selesai 26 Desember 2026**: scrollbar punya jalur sendiri selebar 12 px di tepi panel, di luar baris. Di diff, yang jaraknya tidak bisa diatur, batangnya muat di 8 px yang tersedia. Dilihat di macOS dengan 28 submodule bernama panjang, 100 file, diff yang dilipat, dan pesan commit panjang, pada lebar jendela dan sidebar terkecil. Skala 100%, 125%, 150%, dan 200% dicoba dengan menggambar jendela yang sama pada skala itu. Layar Windows dan Linux sungguhan ikut `REF-P2.01`.

| Interaksi | Respons visual | Durasi awal |
| --- | --- | --- |
| Hover dan tekan tombol | Ubah intensitas latar. Beri respons langsung saat ditekan dan lembutkan saat dilepas. | 80-100 ms |
| Pindah tab atau repo | Alihkan sorotan ke pilihan baru. Teks dan daftar tetap di tempat. | 120-150 ms |
| Buka diff | Tampilkan isi baru dengan perubahan opasitas setelah data siap. Pertahankan lebar panel. | 120 ms |
| Stage atau unstage | Sorot singkat baris tujuan dan perbarui jumlah perubahan setelah Git berhasil. | 160-180 ms |
| Commit atau push berhasil | Ganti indikator proses dengan centang dan teks hasil di lokasi yang sama. | 140 ms untuk transisi |
| Buka Command Palette saat FEAT-04 tersedia | Munculkan panel dengan fade dan pergeseran maksimal 4 pt. Fokus pencarian langsung aktif. | 140-160 ms |

### UX-02: Navigasi dan staging yang stabil

- [x] `UX-02.01` Gunakan transisi singkat yang melambat saat berakhir. Saat pengguna menekan tombol panah dengan cepat, hentikan transisi lama dan ikuti pilihan terakhir. Jangan menunggu animasi untuk memproses input. **Selesai 26 Desember 2026**: tombol panah kini membuka file di atas atau di bawahnya pada Changes dan isi commit, dan berpindah repo saat fokus ada di sidebar. Semua gerak melambat di akhir. Saat pilihan berpindah cepat, hanya sorotan yang terakhir ditinggalkan yang masih memudar. Skenario `arrow keys open the last file, and never show another one in it` menekan panah lebih cepat daripada git membaca diff-nya.
- [x] `UX-02.02` Di [panel diff](crates/gitok-app/src/app/diff.rs), jangan menampilkan isi file lama di bawah judul file baru. Hindari animasi berulang saat refresh, resize, atau saat baris daftar muncul kembali karena scroll. **Selesai 26 Desember 2026**: setiap file dibuka di panel baru yang kosong, dan pembacaan file sebelumnya dibatalkan. Isinya muncul sekali dalam 120 ms sejak datanya siap. Waktu mulainya disimpan bersama datanya, jadi refresh, ubah ukuran, dan gulir tidak mengulangnya. Lebar panel bertahan setelah diff ditutup. Dilihat di macOS.
- [x] `UX-02.03` Saat stage sebagian file, pertahankan posisi baca dan fokus pada hunk yang masih relevan. Jika baris tujuan di luar layar atau banyak file di-stage sekaligus, cukup sorot jumlah perubahan di judul grup tanpa menggulir otomatis. **Selesai 26 Desember 2026**: posisi baca berpindah ke baris terdekat yang tersisa (tes `the_reading_position_moves_to_the_nearest_line_left`), dan Enter berturut-turut men-stage bagian demi bagian (skenario `staging a part with the keyboard moves on to the next part`). Daftar file tetap di tempatnya saat baris bertambah di atasnya, dan fokus pindah ke file berikutnya. Baris tujuan disorot 180 ms, atau jumlah di judul kelompoknya bila barisnya tidak terlihat atau lebih dari satu (tes `the_destination_or_its_count_is_highlighted`). Dilihat di macOS pada kedua tema.

### UX-03: Progres, keberhasilan, dan kegagalan

- [x] `UX-03.01` Tanggapi klik segera dan cegah eksekusi ganda. Tunda kemunculan spinner sekitar 150 ms agar operasi cepat tidak berkedip. Jangan menunda operasi Git atau hasilnya demi animasi. **Selesai 26 Desember 2026**: tombol langsung mati saat ditekan, sedangkan spinner dan keterangannya baru muncul setelah 150 ms (tes `quick_actions_never_mention_their_progress`). Git dan hasilnya tidak ikut ditunda. Setelah commit, tombol yang bergantung pada commit terakhir tetap mati sampai repo selesai dibaca ulang (tes `nothing_uses_what_was_shown_before_the_last_commit`). Sebelumnya tombol itu aktif sebentar dengan data lama, sehingga Push yang ditekan cepat bisa ditolak.
- [x] `UX-03.02` Untuk Auto Commit, tampilkan yang sedang berjalan seperti **Membuat pesan dengan Claude → Pesan siap diperiksa**, dengan nama agent yang sesuai. Setelah pengguna menekan Commit, tampilkan hash singkat begitu Git mengonfirmasinya. **Selesai 26 Desember 2026**: footer menampilkan **Claude is writing the message → ✓ The message is ready** di tempat yang sama, lalu **Committing → ✓ Committed 1a2b3c4** untuk commit-nya. Tanpa AI, pesannya jadi sebelum keterangannya sempat muncul. Skenario `the agent's message waits in the repository it is for` memeriksa keterangannya.
- [x] `UX-03.03` Untuk Push All, tampilkan repo aktif dan urutan seperti **2 dari 4**. Jika gagal, pertahankan pesan, nama repo, dan langkah berikutnya sampai pengguna menanganinya. Jangan pakai persentase buatan atau menampilkan sukses sebelum operasi selesai. **Selesai 26 Desember 2026**: sidebar menampilkan urutan dan repo aktif, misalnya **2 of 4: libs/inti**, dan baru menyebut **Pushed 4 repos** setelah yang terakhir terkirim. Bila gagal, kotak berisi nama repo, urutannya, repo yang belum dikirim, dan pesan git tetap tampil di semua repo, tab, dan Settings. Kotak itu hilang setelah ditutup, Push all diulangi, atau repo itu berhasil dikirim. Skenario `Push all counts its repositories, and keeps the failure in sight` mengujinya. Ketiga tugas dilihat di macOS pada kedua tema.

### UX-04: Aksesibilitas dan pengujian gerak

- [x] `UX-04.01` Hormati preferensi gerak sistem di macOS, Windows, dan Linux jika tersedia. Sediakan opsi **Kurangi animasi** di Gitok untuk lingkungan yang tidak menyediakan preferensi tersebut. Hilangkan pergeseran dan gunakan perubahan instan atau fade singkat. Pastikan status tetap terbaca melalui teks atau ikon tanpa bergantung pada gerak dan warna. **Selesai 26 Desember 2026**: **Settings → Motion** berisi **Follow system** dan **Reduced**. Preferensi sistem dibaca saat Gitok dibuka, dan dibaca ulang setiap kali jendelanya aktif lagi. Gerak Gitok hanya berupa warna dan opasitas, tanpa pergeseran. Bila dikurangi, semuanya langsung selesai dan spinner diam, sedangkan keterangan prosesnya tetap tertulis (skenario `with less motion, the text still says what is running`). Di macOS, jawaban sistemnya ditiru di salinan uji. Mengubah pengaturan yang asli di Windows dan Linux belum dicoba.
- [x] `UX-04.02` Uji dengan mouse, trackpad, dan keyboard pada kedua tema. Coba pindah repo berulang saat diff dimuat, stage banyak file, commit cepat, serta push lambat dan gagal. Pastikan fokus, klik, dan posisi scroll tetap tepat. **Selesai 26 Desember 2026**: tiga hal yang belum teruji kini punya skenario: pindah repo 12 kali selagi diff dibaca, commit yang ditekan tiga kali, dan stage beruntun di tengah daftar panjang. Baris yang terfokus tetap di titik yang sama di layar. Push lambat dan gagal sudah diuji di `UX-03.03`. Klik, usapan trackpad, dan keyboard dilihat di macOS pada kedua tema lewat masukan tiruan, bukan trackpad fisik.
- [x] `UX-04.03` Ukur kelancaran pada repo besar. Batasi animasi pada elemen yang berubah, hindari menghitung ulang layout seluruh diff setiap frame, dan periksa bahwa animasi berhenti meminta frame saat UI diam. **Selesai 26 Desember 2026**: diukur dengan build release di Mac Apple silicon, pada proyek berisi 20.000 file, 5.001 perubahan, dan 20.000 commit. Satu frame selesai dalam 1,4 ms untuk daftar perubahan dan 1,9-2,5 ms untuk diff 36.000 baris, di mana pun posisinya. Saat diam, jendela tidak digambar sama sekali; skenario `motion stops when nothing changes` menjaganya di CI. Stage semua file sempat membekukan jendela 357 ms, dan kini paling lama 5 ms (tes `staging_very_many_files_at_once_does_not_freeze_the_window`).

### Interaksi harian

- [ ] `UX-05` **Skeleton loading**: Tampilkan kerangka sesuai ukuran konten hanya saat pemuatan awal lambat. Pertahankan konten lama saat refresh pada konteks yang sama.
- [ ] `UX-06` **Menu konteks**: Sediakan aksi sesuai repo, branch, commit, file, atau hunk yang dipilih. Pastikan menu keyboard dan klik kanan menargetkan objek yang sama.
- [ ] `UX-07` **Drag and drop staging**: Seret file antara Changes dan Staged. Sorot tujuan yang valid, dukung pembatalan, dan pertahankan alternatif tombol serta keyboard.
- [ ] `UX-08` **Navigasi keyboard**: Uji alur pilih repo → buka diff → stage → commit tanpa mouse. Kembalikan fokus ke pemicu setelah dialog ditutup.
- [ ] `UX-09` **Tampilan kosong**: Bedakan repo bersih, repo tanpa commit, pencarian kosong, dan submodule yang belum diinisialisasi. Berikan langkah berikutnya sesuai keadaan.
- [ ] `UX-10` **Tata letak per repo**: Pulihkan ukuran panel, tab, dan posisi scroll saat kembali ke repo. Tangani file yang sudah hilang dan perubahan ukuran layar.
- [ ] `UX-11` **Tipografi dan ikon**: Seragamkan ukuran, spasi, dan perataan ikon. Periksa keterbacaan hash, angka, dan path panjang di kedua tema.
- [ ] `UX-12` **Tooltip pintasan**: Ambil label dari pemetaan pintasan aktif di OS terkait. Jelaskan alasan ketika aksi dinonaktifkan.
- [ ] `UX-13` **Diff per kata**: Sorot bagian yang berubah di dalam baris. Uji perubahan spasi, Unicode, dan baris panjang.
- [ ] `UX-14` **Quick Preview**: Tekan Space untuk meninjau file terpilih dan Esc untuk kembali. Pertahankan fungsi spasi saat pengguna mengetik.
- [ ] `UX-15` **Back dan Forward**: Telusuri kembali repo, commit, dan diff yang pernah dibuka tanpa mengubah branch atau working tree.
- [ ] `UX-16` **Focus Mode dan Advanced Diff Viewer**. Sediakan **Full Screen** di **Changes** dan saat membandingkan revisi (`FEAT-19`). Sembunyikan panel lain agar diff memenuhi layar dalam mode **Unified** maupun **Side by side**. Pulihkan tata letak sebelumnya saat pengguna menekan `Esc` atau tombol **Exit Full Screen**. Pertahankan file terpilih, mode diff, dan posisi baca saat masuk dan keluar dari layar penuh.
  - [ ] `UX-16.01` Izinkan pengguna menggeser pembatas dua kolom, membungkus baris panjang (**Word Wrap**) dan menyalakan pewarnaan sintaks. Pastikan baris yang berpasangan tetap sejajar saat lebarnya berubah.
  - [ ] `UX-16.02` Sediakan **Ignore Whitespace**, **Expand Context** dan **Show Full File**. Tandai saat perubahan spasi disembunyikan. Sebelum stage atau discard, tampilkan seluruh perubahan yang akan terdampak, termasuk spasi.
  - [ ] `UX-16.03` Cari teks dalam diff dengan `⌘F` atau `Ctrl+F`. Tambahkan peta mini dan tombol **Previous Change** serta **Next Change** untuk berpindah antarbagian yang berubah tanpa keluar dari layar penuh.
  - [ ] `UX-16.04` Sediakan **Mark as Reviewed** dengan penanda dari `FEAT-23`. Buka file di editor pilihan pengguna pada baris yang ditinjau jika baris itu masih ada di working tree.
- [ ] `UX-17` **Pembaca layar**: Uji nama kontrol, urutan fokus, status pilihan, progres, dan pesan gagal dengan VoiceOver, Narrator, dan Orca.
- [ ] `UX-18` **Alur stage, commit, dan push yang ringkas**: Kurangi perpindahan tab dan jarak tombol untuk pekerjaan yang paling sering berurutan. Arahkan pengguna dari baris perubahan ke stage, lalu ke Commit dan Push, tanpa harus mencari tombolnya di sisi lain jendela. Ukur langkah klik dan jarak pointer pada alur pilih repo → buka diff → stage → commit → push, di jendela terlebar maupun tersempit.

## Kandidat fitur tambahan

### Prioritas multi-proyek dan review kode

Urutan usulan ini berlaku untuk pengembangan alur kerja lintas repo dan review kode. Target versi pada roadmap tetap sama.

| Urutan | Key | Hasil yang diharapkan |
| --- | --- | --- |
| 1 | `FEAT-34` | Beberapa proyek terbuka bersamaan di satu sidebar |
| 2 | `UX-16` | Diff layar penuh dengan pencarian dan navigasi antarperubahan |
| 3 | `FEAT-37` | Ringkasan semua repo di Repository Dashboard |
| 4 | `FEAT-38` | Review dan staging lintas repo di All Changes |
| 5 | `FEAT-39` | Tab terpisah untuk setiap repo atau worktree |
| 6 | `FEAT-40` | Pratinjau commit masuk dan keluar sebelum pull atau push |
| 7 | `FEAT-11.02` | Filter Solo dan Hide di Commit Graph |
| 8 | `FEAT-41` | Changelists untuk memisahkan perubahan berdasarkan tugas |
| 9 | `FEAT-10.03` | Rencana sinkronisasi lintas repo dan submodule |
| 10 | `FEAT-42` | Ringkasan kerja harian dari repo pilihan |

### Perluasan Smart Submodule Sync dan Commit Graph

- [ ] `FEAT-10.03` **Smart Workspace Sync**. Perluas `FEAT-10.01` dan `FEAT-10.02` ke repo terpilih dalam workspace. Deteksi hubungan induk dan submodule. Tampilkan simulasi urutan pull, commit, pembaruan pointer, dan push beserta branch dan remote tiap repo. Minta persetujuan sebelum menjalankan rencana. Jika satu langkah gagal, periksa ulang kondisi repo dan lanjutkan hanya langkah yang masih diperlukan tanpa mengulang yang berhasil.
- [ ] `FEAT-11.02` **Solo dan Hide**. Di Commit Graph, tampilkan hanya branch, tag, atau remote pilihan dengan **Solo**, atau sembunyikan yang dipilih dengan **Hide**. Tunjukkan filter aktif dan sediakan **Show All** untuk mengembalikan grafik lengkap tanpa mengubah repo.

### FEAT-18: Issues dan antrean pull request GitHub

Tahap pertama hanya membaca data GitHub untuk repo terpilih. Dari sidebar, pilih repo lalu buka **Issues** atau **Pull Requests**. Tampilkan nama `owner/repo` di atas daftar. Sediakan **Open on GitHub** di halaman detail untuk menanggapi issue, memberi review, atau melakukan merge.

- [ ] `FEAT-18.01` **Pilih repo GitHub**. Kenali URL HTTPS dan SSH dari [daftar remote](crates/gitok-core/src/remote.rs). Jika `origin` mengarah ke fork dan `upstream` ke repo utama, izinkan pengguna memilih sumber Issues dan PR. Simpan pilihan per repo tanpa mengubah konfigurasi Git.
- [ ] `FEAT-18.02` **Issues**. Tampilkan issue terbuka beserta nomor, judul, label, penanggung jawab, dan waktu pembaruan. Sediakan pencarian, filter **Open**, **Closed**, dan **Assigned to me**, serta detail deskripsi dan komentar. Jika memakai [REST Issues](https://docs.github.com/en/rest/issues/issues), keluarkan entri dengan atribut `pull_request` dari daftar dan hitungan issue.
- [ ] `FEAT-18.03` **Pull Requests**. Tampilkan PR terbuka, penulis, branch asal dan tujuan, status draft, keputusan review, dan [status CI](https://docs.github.com/en/pull-requests/reference/status-checks). Sediakan filter **Awaiting review**, **Review requested from me**, **Changes requested**, dan **Checks pending**. Buka detail PR dan diff tanpa checkout.
- [ ] `FEAT-18.04` **Merge Queue**. Tampilkan PR yang sudah masuk antrean per branch tujuan beserta posisinya jika tersedia dari [API GitHub](https://docs.github.com/en/graphql/reference/pulls#mergequeueentry). Bedakan PR yang menunggu review, antrean kosong, dan data antrean yang tidak tersedia. Jangan simpulkan posisi dari urutan PR terbuka.
- [ ] `FEAT-18.05` **Akses dan pembaruan**. Sediakan koneksi akun dengan izin baca sesuai kebutuhan untuk repo privat dan filter pribadi. Lindungi kredensial dari log dan konfigurasi teks biasa. Muat daftar bertahap, sediakan **Refresh**, dan tampilkan waktu pembaruan terakhir. Saat offline, akses ditolak, atau batas API tercapai, jelaskan kendalanya tanpa menghambat pekerjaan Git lokal.
- [ ] `FEAT-18.06` **Abstraksi layanan**. Definisikan antarmuka `HostingProvider` di `gitok-core` untuk membaca issue, PR/MR, hasil review, status CI, dan antrean merge. Mulai dengan `GitHubProvider`. Tangani autentikasi API, [versi REST](https://docs.github.com/en/rest/about-the-rest-api/api-versions), dan paginasi di adapter. Petakan PR dan MR ke model bersama `ChangeRequest`. UI menampilkan istilah dan fitur yang didukung tiap layanan. Tangani perbedaan versi Git lokal secara terpisah di `ENG-07`.
- [ ] `FEAT-18.07` **Verifikasi**. Uji repo publik dan privat, fork dengan dua remote, PR yang muncul di respons Issues, serta PR yang sudah disetujui tetapi belum masuk antrean. Uji juga provider tiruan tanpa Merge Queue. Saat pengguna berpindah repo atau akun, pastikan hasil lama tidak muncul di daftar baru.

### FEAT-19: Bandingkan dua revisi hingga ke dalam submodule

**Contoh penggunaan.** Saat membandingkan tag `v1.4` dan `v1.5` pada repo induk, pengguna melihat bahwa `backend` berubah. Buka baris itu untuk melihat commit dan file yang ikut berubah di `backend`, lalu telusuri `backend/shared` tanpa berpindah branch.

- [ ] `FEAT-19.01` Pilih dua commit, branch, atau tag. Tampilkan ringkasan perubahan dan filter berdasarkan path, jenis file, atau jenis perubahan. Perbandingan tidak mengubah working tree atau staging.
- [ ] `FEAT-19.02` Baca pasangan commit submodule yang tercatat di kedua revisi induk. Bedakan pointer maju, mundur, bercabang, ditambah, atau dihapus. Jika objek belum tersedia secara lokal, jelaskan data yang kurang dan tawarkan fetch.
- [ ] `FEAT-19.03` Hubungkan tampilan ini ke preview Smart Submodule Sync (`FEAT-10`). Pastikan perbandingan tetap benar ketika HEAD lokal submodule berbeda dari kedua revisi.

### FEAT-20: Riwayat operasi dan pemulihan

- [ ] `FEAT-20.01` Tampilkan tindakan Gitok per repo dengan waktu, branch, hasil, dan langkah yang gagal. Hubungkan ke reflog lokal untuk menemukan commit setelah reset, amend, atau penghapusan branch.
- [ ] `FEAT-20.02` Pratinjau diff dan tawarkan pembuatan branch pemulihan dari commit yang masih tersedia tanpa menimpa pekerjaan aktif. Jelaskan bila objek sudah tidak tersedia. Perubahan yang belum pernah tersimpan di Git tidak dijamin dapat dipulihkan lewat reflog.
- [ ] `FEAT-20.03` Tawarkan Undo hanya untuk tindakan yang dapat dibalik dengan aman setelah memeriksa kondisi terbaru. Saat kursor berada di kotak teks, `⌘Z` atau `Ctrl+Z` tetap membatalkan pengetikan. Jangan membalik push secara otomatis.

### FEAT-21: Stage dan unstage per baris

- [ ] `FEAT-21.01` Pilih beberapa baris dalam satu hunk melalui mouse atau keyboard. Tampilkan perubahan yang akan masuk ke commit dan apa yang tetap di working tree.
- [ ] `FEAT-21.02` Uji dua perubahan berdekatan di hunk yang sama, baris berulang, akhir baris berbeda, serta file yang berubah setelah seleksi. Jika pilihan sudah usang, minta pengguna meninjau ulang.

### FEAT-22: Pemeriksaan identitas dan tujuan sebelum commit atau push

- [ ] `FEAT-22.01` Tampilkan identitas Git efektif untuk repo terpilih, branch aktif, dan remote tujuan pada aksi terkait. Izinkan pengguna menandai identitas yang diharapkan untuk workspace kerja dan pribadi tanpa mengubah konfigurasi global.
- [ ] `FEAT-22.02` Peringatkan hanya jika ada ketidaksesuaian. Tampilkan repo yang terdampak di preview operasi massal dan periksa ulang target sebelum eksekusi melalui aturan `REF-P0`.

### FEAT-23: Lanjutkan review dari perubahan terakhir

- [ ] `FEAT-23.01` Simpan penanda review lokal per file dan pasangan revisi. Saat pengguna kembali, tampilkan file yang berubah sejak ditinjau dan pertahankan posisi baca pada file yang tidak berubah.
- [ ] `FEAT-23.02` Terapkan pada perbandingan revisi dan Agent Worktrees. Jika agent mengedit ulang satu file dari dua puluh file yang sudah diperiksa, hanya file itu yang perlu ditinjau ulang. Jika acuan perbandingan berganti, jelaskan perubahan cakupan.

### Riwayat lokal dan snapshot

- [ ] `FEAT-24` **Local History**: Simpan riwayat lokal perubahan yang belum di-commit. Izinkan pengguna membandingkan dan memulihkan versi file yang pernah direkam. Batasi masa simpan, penggunaan disk, dan cakupan file sensitif.
- [ ] `FEAT-25.01` **Workspace Snapshots**: Simpan snapshot bernama sebelum menjalankan agent atau mengubah banyak repo. Catat branch, HEAD, staging, perubahan lokal, dan pointer submodule per repo. Tampilkan pengecualian serta ukuran sebelum menyimpan.
- [ ] `FEAT-25.02` **Compare dan Restore**: Bandingkan snapshot dengan kondisi saat ini, pilih repo yang ingin dipulihkan, dan tampilkan potensi bentrok. Uji pemulihan partial staging dan submodule bertingkat tanpa menimpa edit baru.
- [ ] `FEAT-25.03` **Penyimpanan snapshot**: Beri pilihan untuk mengecualikan file sensitif, mengatur kuota dan masa simpan, serta menghapus snapshot lokal. Tandai snapshot yang hanya berhasil sebagian.

### Alat kerja Git

- [ ] `FEAT-26` **Git Activity Console**: Tampilkan perintah Git yang sudah disamarkan, durasi, status, dan penyebab kegagalan. Gunakan catatan dari `ENG-05` dan tautkan ke riwayat `FEAT-20`.
- [ ] `FEAT-27` **Commit Templates**: Sediakan template per proyek dan format Conventional Commits untuk pesan manual maupun otomatis. Pertahankan draft yang sudah diketik.
- [ ] `FEAT-28` **Repository Profiles**: Pisahkan profil kerja, pribadi, dan klien. Tampilkan identitas aktif per repo serta dampak perubahan sebelum menyimpan. Hubungkan dengan `FEAT-22`.
- [ ] `FEAT-29` **Git LFS Management**: Deteksi ketersediaan Git LFS, tampilkan pola dan status file besar, lalu uji pelacakan serta pengambilan konten LFS.
- [ ] `FEAT-30` **Tag dan rilis**: Buat tag pada commit terpilih dan susun draf catatan rilis dari rentang tag. Pisahkan pembuatan lokal dari publikasi.
- [ ] `FEAT-31` **Git Bisect Assistant**: Pilih revisi yang baik dan bermasalah, pandu penilaian tiap langkah, lalu tampilkan hasil dan kembalikan pengguna ke kondisi awal saat selesai atau dibatalkan.
- [ ] `FEAT-32` **Gitignore Assistant**: Jelaskan aturan yang membuat path diabaikan. Pratinjau perubahan aturan dan file yang akan terpengaruh sebelum menyimpan.
- [ ] `FEAT-33` **Repository Health**: Ringkas masalah konfigurasi, upstream, operasi tertunda, dan submodule. Tawarkan langkah perbaikan yang dapat ditinjau pengguna.
- [ ] `FEAT-34` **Multi-Project Sidebar**. Tampilkan beberapa proyek atau workspace sekaligus di satu sidebar. Pengguna bisa menambahkan proyek tanpa mengganti proyek aktif, lalu berpindah repo dengan satu klik. Pertahankan navigasi dan draf setiap repo. Koordinasikan operasi saat beberapa tab atau jendela membuka worktree yang sama.
  - [ ] `FEAT-34.01` Sediakan **Add Repository** dan **New Group**. Izinkan pengguna membuka atau menutup grup, menyematkan favorit, serta menyeret repo dan grup untuk mengubah susunan tanpa memindahkan folder di disk. Pulihkan susunan dan grup yang terbuka saat Gitok dijalankan kembali.
  - [ ] `FEAT-34.02` Tampilkan branch, jumlah perubahan, konflik, dan commit masuk atau keluar per repo (`FEAT-09.02`). Ringkas status pada judul grup meski grup tertutup. Tambahkan pencarian nama serta filter **All**, **Changed**, **Conflicts**, **Unpushed**, dan **Behind**.
  - [ ] `FEAT-34.03` Jalankan **Fetch** atau **Push** untuk satu grup atau beberapa repo terpilih. Tampilkan daftar target sebelum push dan hasil per repo. Uji repo yang muncul di grup dan favorit agar satu operasi hanya dijalankan sekali.
  - [ ] `FEAT-34.04` Tawarkan pemantauan folder pilihan. Saat repo baru terdeteksi, tampilkan pilihan untuk menambahkannya ke grup terkait. Gunakan aturan pemindaian dan penanganan submodule dari `FEAT-09`.
  - [ ] `FEAT-34.05` Izinkan pengguna memberi label warna dan ikon pada proyek atau repo. Nama dan status harus tetap terbaca tanpa mengandalkan warna.
- [ ] `FEAT-35` **Patch Management**: Buat dan ekspor patch dari perubahan terpilih. Pratinjau penerapan patch, periksa kecocokan, dan laporkan konflik sebelum mengubah file.
- [ ] `FEAT-36` **Switch tema aplikasi**: Ke depan, Gitok harus bisa mengganti tema aplikasi. **Settings → Appearance** saat ini sudah memilih sistem, terang, atau gelap (`FEAT-05.01`). Fitur ini menambahkan pilihan tema tampilan lain, menerapkan paletnya ke seluruh jendela, dan menyimpan pilihan untuk sesi berikutnya. Setiap tema harus tetap terbaca, termasuk status, diff, dan fokus keyboard.

### Pengelolaan proyek dan perubahan lintas repo

**Contoh penggunaan.** Satu tugas mengubah `frontend` dan `backend` di proyek Toko. Pilih grup Toko di sidebar, buka **All Changes**, lalu tinjau perubahan kedua repo dalam layar penuh. Stage file yang relevan dan periksa dua draf commit terpisah. Perubahan di proyek lain tetap utuh.

- [ ] `FEAT-37` **Repository Dashboard**. Ringkas semua proyek dalam satu halaman. Tampilkan jumlah repo yang berubah, berkonflik, atau punya commit yang belum dikirim. Tampilkan branch, jumlah perubahan, dan commit masuk atau keluar pada tiap baris. Klik baris untuk membuka repo atau pilih beberapa baris untuk menjalankan aksi dari `FEAT-34.03`.
- [ ] `FEAT-38` **Universal Changes**. Di **All Changes**, tampilkan perubahan dari semua proyek terbuka atau grup pilihan. Kelompokkan menurut proyek, repo, atau jenis perubahan. Izinkan review, stage, dan unstage langsung dari daftar. Tampilkan repo dan branch tujuan di setiap diff. Pisahkan pratinjau, pesan, dan hasil commit per repo. Uji dua repo dengan nama file yang sama dan staging sebagian.
- [ ] `FEAT-39` **Repository Tabs**. Buka repo atau worktree di tab atau jendela baru tanpa menutup tab aktif. Pertahankan pilihan file, posisi baca, dan draf saat berpindah. Bedakan repo bernama sama dan pastikan operasi yang masih berjalan tetap terlihat setelah tab ditutup.
- [ ] `FEAT-40` **Incoming & Outgoing Commits**. Klik angka ↓ atau ↑ untuk melihat daftar commit dan diff sebelum pull atau push. Tampilkan branch pembanding, tujuan push, dan waktu fetch terakhir. Jika data belum tersedia, jelaskan apakah pengguna perlu melakukan fetch atau menetapkan upstream.
- [ ] `FEAT-41` **Changelists**. Kelompokkan perubahan lokal secara manual ke daftar bernama, misalnya *Perbaikan login* dan *Dokumentasi*. Izinkan pengguna memindahkan perubahan ke daftar lain, meninjau isinya, lalu membuat commit terpisah untuk tiap daftar. Pertahankan staging di luar pilihan. Hubungkan daftar ini dengan usulan pengelompokan dari `FEAT-14`.
- [ ] `FEAT-42` **AI Daily Summary**. Buat draf laporan harian dari commit pengguna di repo pilihan. Pisahkan pekerjaan yang sudah di-commit hari ini dari perubahan lokal yang masih terbuka. Sediakan ringkasan lokal, pilihan penyusunan oleh agent sesuai `ENG-12`, serta pratinjau yang bisa diedit dan disalin sebagai Markdown untuk standup.

### Penelusuran riwayat, konflik, dan sesi kerja

- [ ] `FEAT-43` **Browse Repository at Commit**. Dari History, jelajahi folder dan isi file pada commit pilihan tanpa checkout. Buka diff terhadap versi di working tree tanpa mengubah file atau staging.
- [ ] `FEAT-44` **External Diff Tool**. Izinkan pengguna memilih aplikasi pembanding di Settings dan membuka kedua versi file dari `UX-16`. Pastikan urutan versi sesuai tampilan Gitok dan jelaskan bila aplikasi tidak tersedia.
- [ ] `FEAT-45` **Smart Conflict Prediction**. Sebelum merge, tampilkan pratinjau hasil penggabungan dan file yang berpotensi bentrok tanpa mengubah working tree atau staging. Jika salah satu branch berubah, hitung ulang pratinjau. Hubungkan konflik saat merge dengan `FEAT-15`.
- [ ] `FEAT-46` **Workspace Sessions**. Simpan sesi bernama seperti *Kantor*, *Klien*, atau *Pribadi*. Pulihkan proyek terbuka, tab, branch yang sedang dilihat, draf commit, dan posisi review. Jika branch aktif di disk berubah, tampilkan keadaan terbaru tanpa checkout otomatis. Gunakan `UX-10` dan `ENG-04` untuk pemulihan tampilan dan sesi.

### Referensi desain

- Untuk sidebar dan operasi lintas repo, pelajari [Workspaces di GitKraken](https://help.gitkraken.com/gitkraken-desktop/workspaces/), [pengelompokan repo di Tower](https://www.git-tower.com/help/guides/manage-repositories/organize-repositories/mac), dan [tampilan multi-repo di VS Code](https://code.visualstudio.com/docs/sourcecontrol/repos-remotes).
- Untuk navigasi dan review, lihat [tab repo](https://help.gitkraken.com/gitkraken-desktop/interface/), [Solo dan Hide](https://help.gitkraken.com/gitkraken-desktop/hiding-and-soloing/), dan [diff di GitKraken](https://help.gitkraken.com/gitkraken-desktop/diff/), serta [pengaturan diff di GitHub Desktop](https://docs.github.com/en/desktop/making-changes-in-a-branch/committing-and-reviewing-changes-to-your-project-in-github-desktop).
- Untuk pengelompokan pekerjaan dan penelusuran riwayat, lihat [changelists di IntelliJ IDEA](https://www.jetbrains.com/help/idea/managing-changelists.html) dan [penelusuran file pada commit di Fork](https://fork.dev/).

Untuk pemulihan, pelajari [reflog di Tower](https://www.git-tower.com/help/guides/commit-history/reflog/mac) dan [Undo](https://www.git-tower.com/help/guides/faq-and-tips/undoing-things/mac). Untuk staging dan perbandingan, lihat [seleksi per baris di Fork](https://git-fork.com/) dan [Changeset di Kaleidoscope](https://kaleidoscope.app/). Gunakan [panduan gerak Apple](https://developer.apple.com/design/human-interface-guidelines/motion) sebagai acuan interaksi. Durasi di atas adalah usulan awal untuk Gitok.

## Kualitas teknis

### Pengujian dan keandalan

- [ ] `ENG-01` **Benchmark**: Catat hasil awal dan bandingkan dengan [target performa](#target-performa) pada perangkat acuan setiap OS. Simpan konfigurasi dan hasil agar pengujian bisa diulang.
- [ ] `ENG-02` **Regresi visual**: Bandingkan tangkapan layar referensi pada tema terang dan gelap, berbagai skala layar, serta keadaan kosong, memuat, dan gagal.
- [ ] `ENG-03` **Tes GUI end-to-end**: Otomatiskan alur buka repo, stage sebagian, commit, pindah branch, serta kegagalan Sync menggunakan repo dan remote sementara.
- [ ] `ENG-04` **Pemulihan sesi**: Uji penghentian mendadak saat operasi berjalan. Pulihkan draft dan konteks yang masih valid, laporkan pekerjaan terputus, dan cocokkan ulang dengan status aktual Git.
- [ ] `ENG-05` **Log dan diagnosis**: Catat operasi, durasi, dan hasil secara terstruktur. Batasi masa simpan, samarkan data sensitif, dan tampilkan pratinjau laporan sebelum pengguna mengekspor.
- [ ] `ENG-06` **Migrasi konfigurasi**: Beri versi pada format pengaturan. Uji upgrade, konfigurasi rusak, dan pemulihan dari cadangan untuk kanal Dev dan production.
- [ ] `ENG-07` **Kompatibilitas Git**. Tentukan versi minimum dari perintah yang digunakan. Jika opsi atau format keluaran berbeda antarversi, periksa kemampuan Git yang dipilih pengguna dan tangani perbedaannya di `gitok-core`. Sediakan cara alternatif yang setara bila tersedia. Jika tidak, jelaskan batasan pada fitur terkait. Uji versi minimum dan versi lebih baru pada tiap OS tanpa menyebarkan pemeriksaan versi ke UI atau adapter layanan.
- [ ] `ENG-08` **Uji beban**: Uji repo besar dengan ribuan perubahan, riwayat panjang, dan ratusan submodule. Ukur pemindaian, scroll, penggunaan memori, dan jumlah proses Git aktif.

### Distribusi dan privasi

- [ ] `ENG-09` **Lokalisasi**: Pisahkan teks UI dari logika. Uji format tanggal, angka, bentuk jamak, Unicode, serta terjemahan yang lebih panjang.
- [ ] `ENG-10` **Lisensi**: Inventarisasi lisensi dependensi, ikon, font, dan aset yang ikut dikirim. Periksa setiap paket distribusi beserta pemberitahuan lisensinya.
- [ ] `ENG-11` **Update dan rollback**: Verifikasi paket sesuai kanal, OS, dan arsitektur. Uji unduhan terputus, instalasi gagal, dan kembali ke versi sebelumnya tanpa kehilangan konfigurasi.
- [ ] `ENG-12` **Privasi AI**: Sebelum merilis mode AI, jelaskan data yang diteruskan ke agent dan cakupannya. Sediakan pengecualian file sensitif, hindari menyimpan diff di log, dan verifikasi bahwa pembuatan pesan lokal tidak memanggil agent atau jaringan.
- [ ] `ENG-13` **Update di dalam aplikasi**: Tombol Update pada penanda versi baru mengunduh paket yang sesuai kanal, OS, dan arsitektur, memverifikasinya, lalu mengganti aplikasi dan menjalankan ulang tanpa langkah manual. Bila unduhan atau pemasangan gagal, versi lama tetap terpakai dan pengguna diberi tahu alasannya. Periksa juga bahwa versi yang sama tidak pernah ditawarkan sebagai update.

### Target performa

Angka berikut merupakan sasaran awal untuk `ENG-01`. Belum ada hasil pengukuran. Catat OS, perangkat, versi Gitok, ukuran repo, dan kondisi cache untuk setiap hasil. Centang tiap metrik setelah targetnya terverifikasi pada perangkat acuan dan lampirkan hasil per OS.

- [ ] `ENG-01.01` Startup dingin hingga jendela siap menerima input **< 1 detik**.
- [ ] `ENG-01.02` Waktu dari input hingga respons visual pertama **< 100 ms**.
- [ ] `ENG-01.03` Kelancaran animasi **≥ 60 FPS** pada layar yang mendukung.
- [ ] `ENG-01.04` Penggunaan CPU saat aplikasi diam **< 1%**.
- [ ] `ENG-01.05` Penggunaan RAM saat aplikasi diam **< 150 MB**.
- [ ] `ENG-01.06` Waktu menampilkan data repo dari cache **< 100 ms**.

## Persiapan rilis stabil v1.0.0

- [ ] `REL-01` Ukur respons UI dan pemakaian sumber daya pada workspace besar, lalu uji ulang alur utama dengan banyak repo dan submodule.
- [ ] `REL-02` Otomatiskan paket per OS. Pertahankan build universal macOS dengan Developer ID dan notarization, siapkan distribusi Windows bertanda tangan, dan pilih format paket Linux berdasarkan distro yang diuji. **Belum selesai**: [workflow rilis](.github/workflows/release.yml) mengemas macOS, Windows, dan Linux setelah CI di `main` lulus, lalu menerbitkan atau melengkapi GitHub Release sampai kesepuluh paket ada: zip dan `.dmg` macOS universal, zip, zip portable, dan installer Windows x64, serta `.tar.gz`, AppImage, `.deb`, `.rpm`, dan Flatpak Linux x86-64. Skripnya [package-macos.sh](scripts/package-macos.sh), [package-windows.ps1](scripts/package-windows.ps1), dan [package-linux.sh](scripts/package-linux.sh). Rilis `v0.2.1` sempat terbit tanpa paket karena tag dibuat manual sementara `Cargo.toml` masih `0.2.0`. Tanda tangan Developer ID, notarization, dan distribusi Windows bertanda tangan masih terbuka. Paket Linux belum diuji di distro selain Ubuntu 24.04. **Checkpoint 27 Desember 2026**. Izin eksekusi [skrip Linux](scripts/package-linux.sh) untuk `ISSUE-01` sudah diperbaiki dan teruji di checkout sementara. Pembuatan dan pengunggahan lima paket `release-linux` masih perlu diverifikasi di Ubuntu. **Checkpoint rilis berbasis tag**. [Workflow](.github/workflows/release.yml) dipicu oleh push tag `vX.Y.Z` setelah CI pada commit di main lulus. [Skrip versi](scripts/release-version.py) memperbarui kedua berkas Cargo saat build. Setelah publikasi, bot membuka PR ke main. actionlint dan simulasi lokal v0.6.0 lulus. Verifikasi build, publikasi, dan izin PR di GitHub Actions masih menunggu. **Checkpoint kuota 5%**. Pekerjaan dihentikan sebelum commit dan push ke `origin/main`. Perubahan masih di direktori kerja.
- [ ] `REL-03` Dari paket sebenarnya di tiap OS, uji instalasi bersih, peluncuran dari desktop, upgrade yang mempertahankan konfigurasi, pemisahan Dev dan production, nomor versi, dan tautan update yang sesuai OS serta arsitektur.

## Ditunda sampai ada kebutuhan nyata

- [ ] `FEAT-18.08` **GitLab**. Setelah integrasi GitHub, tambahkan adapter GitLab melalui `HostingProvider` bila dibutuhkan. Gunakan istilah **Merge Requests (MR)** di UI GitLab dan petakan status review serta pipeline sesuai kemampuan layanan.

Editor kode dan terminal bawaan, chatbot, marketplace plugin, Kanban, sinkronisasi cloud, serta agent tambahan di luar Claude, OpenCode, dan Hermes tetap di luar cakupan roadmap ini.
