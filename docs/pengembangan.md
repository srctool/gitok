# Panduan development

## Persiapan

Pasang [Rust](https://rustup.rs) 1.100 atau lebih baru dan
[Git](https://git-scm.com) 2.38 atau lebih baru, lalu peralatan build untuk OS Anda.

**macOS.** Cukup Command Line Tools. Xcode lengkap tidak diperlukan, karena
shader dikompilasi saat aplikasi berjalan.

```sh
xcode-select --install
```

**Windows.** Pasang [Visual Studio Build
Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) dengan
komponen *Desktop development with C++*, dan
[Git for Windows](https://git-scm.com/download/win).

**Linux.** Contoh untuk Ubuntu dan Debian:

```sh
sudo apt install build-essential cmake pkg-config \
  libxkbcommon-dev libxkbcommon-x11-dev libfontconfig-dev libfreetype-dev
```

CI membangun dan menguji Gitok dari checkout bersih di ketiga OS. Runner Windows
sudah membawa Build Tools, jadi hanya pemasangannya yang belum dicoba.

## Perintah harian

```sh
cargo run -p gitok-app -- /path/ke/proyek   # jalankan
cargo test --workspace                      # semua tes
cargo test -p gitok-core --test parts       # satu berkas tes
./build-app.sh                              # Gitok Dev.app, khusus macOS
```

Kompilasi pertama membangun seluruh GPUI, jadi butuh beberapa menit dan beberapa
GB. Sesudahnya hanya crate Gitok yang dikompilasi ulang.

## Sebelum commit

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo test -p gitok-app --features production --test channel --locked
```

Clippy dijalankan dua kali karena Gitok Dev dan Gitok production adalah varian
yang berbeda. Jalankan kedua perintah tes berurutan: keduanya menulis program ke
tempat yang sama, dan tes kanal akan gagal bila tertimpa varian lain.

CI menjalankan pemeriksaan yang sama di macOS, Windows, dan Linux. CI juga
memindahkan file ke Trash dan membuka jendela sungguhan di masing-masing OS. Untuk
mencoba jendelanya sendiri:

```sh
cargo run -p gitok-app -- --check-window /path/ke/proyek
```

Jalankan alur kerja di aplikasi sungguhan, sekitar satu menit. Repo dan remote-nya
sementara, dan konfigurasi Git Anda tidak dipakai. CI menjalankannya di macOS,
Windows, serta Linux dengan X11 dan Wayland:

```sh
cargo test -p gitok-app --test flows -- run
```

Untuk menguji prasyarat di jendela Dev, jalankan dari Bash.

```sh
GITOK_CHECK_PREREQUISITES=1 cargo test --locked -p gitok-app --test flows -- run
```

Tes membuka empat proses dengan PATH dan pengaturan sementara. Skenario
mencakup tanpa CLI, hanya GitHub CLI, hanya Git, serta keduanya. Program
`gh` tiruan menandai setiap pemanggilan sehingga tes gagal bila startup
memakainya. Saat Git belum tersedia, tes memeriksa panduan instalasi,
menambahkan perantara Git ke PATH yang sama, lalu memicu **Check again**.
Proyek dan kedua submodule harus terbaca tanpa membuka ulang jendela.

Ganti nilai `1` dengan `desktop` untuk peluncuran tanpa `TERM`. Tes ini
memakai bundle sementara lewat LaunchServices di macOS, shortcut
`.lnk` lewat Windows PowerShell di Windows, dan entri `.desktop` lewat
`/usr/bin/gio launch` di Linux. Di Ubuntu, pasang `libglib2.0-bin` untuk
menyediakan GIO. Setiap peluncur memakai folder sementara dan tes menunggu
konfirmasi dari Gitok sendiri. CI mencakup mode desktop dan terminal
di macOS, Windows, Linux X11 dan Wayland.

Untuk [uji beban proyek besar](benchmarks/README.md#uji-beban-proyek-besar),
jalankan `python3 scripts/benchmark.py --load --release > beban.json`.
Perintah ini membuka aplikasi dan membuat repo sementara.

Untuk menjalankan hanya [alur GUI dari membuka repo hingga mencoba ulang Sync](../crates/gitok-app/src/app/flows/end_to_end.rs), gunakan perintah berikut di Bash.

```sh
GITOK_CHECK_E2E=1 cargo test --locked -p gitok-app --test flows -- run
```

Skenario ini juga berjalan dalam rangkaian lengkap di atas. Tes membuka repo
dengan menjatuhkan file ke jendela, memilih baris pertama dan ketiga dari
tiga baris tambahan, lalu memeriksa isi indeks, commit, dan file kerja.
Setelah baris kedua masuk commit terpisah, tes berpindah dari `main` ke
`topic` dan kembali ke `main` melalui tombol **Switch**.

Hook `pre-receive` pada remote lokal sementara menolak push saat **Sync**.
Tes memeriksa pesan penolakan, kegagalan push di Activity, dua commit lokal
yang belum terkirim, dan posisi branch di kedua repo. Tes membuka **Preview
diagnostics** dan membandingkan JSON dengan data untuk clipboard dan berkas
sementara. Tes ini tidak mengganti clipboard sistem atau membuka dialog
penyimpanan. Setelah hook dilepas,
klik **Sync** kedua harus menerbitkan commit yang sama dan mengembalikan
penghitung ahead dan behind ke nol.

Buka **Repository Health** lewat palet perintah untuk meninjau masalah per
repo. Jalankan tes panel dengan perintah berikut.

```sh
GITOK_CHECK_HEALTH=1 cargo test --locked -p gitok-app --test flows -- run
```

Tes membuat dua kegagalan Stage di submodule berbeda. Setelah satu kunci
dilepas dari luar Gitok, **Check again** hanya boleh menghapus laporan yang
sudah pulih. **Review** harus membuka repo yang masih terkunci. Tes juga
memeriksa perubahan staging sebelum percobaan ulang, pergantian proyek saat
Commit berjalan, serta perubahan tujuan selama **Check remote**. Jalankan
juga skenario UPSTREAM, COMMIT_RECOVERY, SYNC_RECEIPTS, RECOVERY dan REPLAY
untuk memeriksa alur pemulihan terkait.

Untuk menguji [pemulihan sesi setelah proses terputus](../crates/gitok-app/src/app/flows/recovery.rs), jalankan terpisah dari rangkaian biasa.

```sh
GITOK_CHECK_RECOVERY=1 cargo test --locked -p gitok-app --test flows -- run
```

Program tes menghentikan paksa hanya proses Gitok Dev yang dibuatnya
saat Commit di submodule sedang berlangsung. Setelah proses Git anak selesai,
tes membuat branch baru, melakukan stage satu file, dan mengedit file lain di
repo sementara. Dua peluncuran berikutnya tanpa argumen folder memeriksa
pemulihan tab History dan draf, pemberitahuan operasi terputus, HEAD, indeks
dan file kerja aktual, serta memastikan tidak ada pengulangan commit atau
pemulihan kedua.

Tes yang sama menghentikan Gitok sebelum Push ke origin dikirim dan setelah
server fork menerima Push manual ke branch lain, tepat sebelum Gitok menerima
hasilnya. Saat dibuka kembali, klik **Check remote** harus membedakan commit
yang belum ada dari commit yang sudah diterima. Perubahan alamat dan server
offline harus menghasilkan status belum pasti. Tes memeriksa jumlah Push,
HEAD, staging, dan perbandingan dengan hasil Fetch terakhir.

Untuk menguji penolakan Commit dan percobaan ulang, sediakan `ssh-keygen`
di PATH lalu jalankan perintah berikut.

```sh
GITOK_CHECK_COMMIT_RECOVERY=1 cargo test --locked -p gitok-app --test flows -- run
```

Tes memakai repo, kunci SSH dan daftar penanda tangan sementara. Periksa draf
setelah identitas kosong, kunci signing belum tersedia, lalu hook mengubah
staging dan menolak Commit. Satu persetujuan setelah perbaikan harus memanggil
hook satu kali dan menghasilkan satu commit dengan tanda tangan yang valid.

Untuk menguji **Review remaining steps** dan **Push All** setelah koneksi
terputus saat Push submodule, jalankan perintah berikut.

```sh
GITOK_CHECK_SYNC_RECEIPTS=1 cargo test --locked -p gitok-app --test flows -- run
```

Tes memakai server lokal dan simulasi hilangnya balasan. Pastikan induk tetap
utuh saat server offline, lalu periksa jumlah Push anak dan pointer yang
diterima remote induk setelah persetujuan berikutnya.

Untuk [regresi visual](../crates/gitok-app/tests/visual/README.md) di macOS,
jalankan `GITOK_VISUAL=check cargo test --locked -p gitok-app --features visual-tests --test flows -- run`.
Tes membandingkan 12 tampilan Gitok Dev dengan gambar referensi.

Untuk menguji **All Changes** dengan dua repo dan file bernama sama,
jalankan `GITOK_CHECK_ALL_CHANGES=1 cargo test -p gitok-app --test flows --locked -- run`
di Bash. Tes memakai dua branch berbeda dan memeriksa isi staging,
file kerja serta draf di tiap repo.

Untuk menguji stage dan unstage per baris, jalankan
`cargo test -p gitok-core --test parts --locked`. Uji interaksi keyboard
dan mouse di Bash dengan
`GITOK_CHECK_LINES=1 cargo test -p gitok-app --test flows --locked -- run`.

Untuk menguji pemilihan dan pemulihan agent saja, jalankan
`GITOK_CHECK_AGENTS=1 cargo test -p gitok-app --test flows --locked -- run`
di Bash. Tes memakai CLI tiruan dan memasangnya di folder sementara saat
Settings terbuka. Skenario yang sama ikut dalam alur lengkap di CI.

### Agent sungguhan

Tes biasa memakai agent tiruan. Sebelum merilis, mintalah pesan dari Claude,
OpenCode, dan Hermes yang terpasang. Perintah ini memakai akun Anda, mengirim diff
contoh, dan memeriksa bahwa perintah yang diselipkan di dalam diff diabaikan:

```sh
cargo test -p gitok-core --test agents -- --ignored --nocapture
```

## Susunan kode

| Folder | Isi |
| --- | --- |
| `crates/gitok-core` | Operasi Git, tanpa UI |
| `crates/gitok-core/tests` | Tes terhadap repo Git sementara |
| `crates/gitok-app/src/app` | Keadaan aplikasi, antrean, dan tampilan setiap halaman |
| `crates/gitok-app/tests/flows.rs` | Alur kerja di aplikasi sungguhan; skenarionya di `src/app/flows.rs` |
| `crates/gitok-app/src/platform` | Yang berbeda di setiap OS: jendela, pintasan, folder pengaturan, konsol, keluar, dan Trash |
| `crates/gitok-app/src/components.rs` | Bagian tampilan yang tidak mengenal keadaan aplikasi |
| `crates/gitok-app/src/theme.rs` | Ukuran teks, jarak, dan arti setiap warna. Tesnya memeriksa kontras di keempat palet |
| `crates/gitok-app/src/motion.rs` | Durasi gerak, dan latar untuk yang ditunjuk, ditekan, atau dipilih |
| `scripts` | Pembuatan paket rilis untuk macOS, Windows, dan Linux |
| `packaging/linux` | Berkas Flatpak dan metadata desktop Linux |

Alasan di balik susunan ini ada di [keputusan arsitektur](keputusan.md). Siapa
memiliki apa, dan cara menambah operasi baru, dijelaskan di [arsitektur](arsitektur.md).

## Bahasa dan penamaan

Semua nama dalam kode wajib menggunakan bahasa Inggris. Aturan ini berlaku
untuk kode aplikasi, skrip, dan tes, termasuk nama skenario pengujian.

| Elemen Rust | Gaya penulisan | Contoh |
| --- | --- | --- |
| Fungsi, metode, variabel, parameter, field, modul, dan file kode | `snake_case` | `clone_repository`, `destination`, `create.rs` |
| Fungsi tes | `snake_case` yang menjelaskan perilaku yang diuji | `a_clone_stays_in_the_chosen_folder` |
| Tipe, trait, dan varian enum | `UpperCamelCase` | `GitError`, `NoFolder` |
| Konstanta dan variabel statis | `SCREAMING_SNAKE_CASE` | `CANCELLED` |

Gunakan bahasa Inggris juga untuk teks antarmuka, pesan galat, pesan
assertion, dan data contoh umum dalam tes. Pertahankan karakter khusus
dan teks multibahasa bila diperlukan untuk menguji Unicode atau nama file.
Komentar kode dan dokumentasi tetap ditulis dalam bahasa Indonesia.

[Tes penamaan](../crates/gitok-app/tests/naming.rs) berjalan di CI bersama
tes aplikasi. Jalankan `cargo test -p gitok-app --test naming --locked` untuk
memeriksa kedua crate secara lokal. Tes ini mendeteksi enam istilah yang
ditemukan saat audit pada nama dalam kode Rust. Komentar dan isi string
dilewati. Periksa istilah baru, skrip, serta pesan saat meninjau perubahan.

## Copywriting

Dokumentasi, komentar, roadmap, dan catatan rilis ditulis dalam bahasa
Indonesia yang natural: singkat, langsung, dan tidak terdengar seperti
terjemahan atau buatan mesin. Aturan berikut wajib dipakai setiap kali
menambah atau mengubah teks.

- Jangan memakai em dash atau en dash. Gunakan koma, titik, titik dua, atau
  tanda hubung (-) sesuai konteks. Rentang angka memakai tanda hubung,
  misalnya `80-100 ms`.
- Hindari kalimat yang kaku atau berlebihan. Utamakan kalimat pendek yang
  mudah dipahami, dan jangan ulang informasi yang sudah jelas.
- Pertahankan istilah yang sudah dipakai. Kata "usulan" tetap dipakai untuk
  saran yang bisa ditolak pengguna, bukan "saran" atau padanan lain.
- Jangan mengubah makna, alur bisnis, atau maksud teks asli saat merapikan
  kalimat.
- Gaya teks antarmuka tetap mengikuti bagian [Bahasa dan penamaan](#bahasa-dan-penamaan):
  berbahasa Inggris, sedangkan penjelasan di sekitarnya berbahasa Indonesia.

## Katalog teks antarmuka

Gitok saat ini memakai satu katalog [bahasa Inggris](../crates/gitok-app/src/i18n/en.rs).
Aplikasi memilih katalog saat kompilasi. Tidak ada pemilih bahasa antarmuka
atau pembacaan bahasa OS. Pilihan bahasa di **Commit message preferences**
hanya berlaku untuk pesan commit yang dihasilkan.

Untuk label tetap, gunakan konstanta bernama sesuai fungsi kontrol, misalnya
`crate::i18n::navigation::OPEN_FOLDER`. Untuk kalimat dengan nilai dinamis,
gunakan fungsi dengan parameter bernama di modul katalog yang sesuai.
Contohnya, `crate::i18n::success::merged(source, into)` mengatur urutan
nama branch. Compiler memeriksa nama key dan tipe argumen.

- Gunakan `Count::Repository.label(count)` untuk jumlah repo. Fungsi ini
  menghasilkan `1 repository` atau `1,234 repositories` sesuai jumlahnya.
- Gunakan `utc_date_time` dan `utc_time` untuk waktu UTC pada tampilan.
  Format data JSON diagnosis ditentukan tersendiri agar tetap stabil.
- Gunakan nilai enum untuk memilih tindakan dan status. Biarkan argumen Git,
  nama berkas, ID kontrol, dan pengenal yang tersimpan terpisah dari teks.
  Nama branch, path, hash, dan keluaran program tetap berasal dari sumbernya.

Jalankan tes format dan uji label panjang di sesi desktop dengan perintah
berikut. Uji GUI memakai label Inggris yang diperpanjang, aksen dan emoji.
Tes mengeklik keenam tab di jendela 800 × 480 dan memeriksa perpindahan
halaman serta susunan tab ke baris berikutnya.

```sh
cargo test --locked -p gitok-app --bin gitok i18n::
GITOK_CHECK_I18N=1 cargo test --locked -p gitok-app --test flows -- run
```

## Kompatibilitas Git

`GitProgram::verify` di [gitok-core](../crates/gitok-core/src/git.rs) memeriksa
versi program dari PATH atau pilihan pengguna sebelum aplikasi mengaktifkannya.
Batas minimum Git 2.38 ditentukan oleh simulasi merge. Pemeriksaan menggunakan
angka mayor dan minor agar akhiran Apple Git dan Git for Windows tetap diterima.

| Fitur | Perintah yang menentukan perilaku |
| --- | --- |
| Pratinjau merge | [`merge-tree --write-tree --name-only --no-messages -z`](https://git-scm.com/docs/git-merge-tree/2.38.0) menghitung pohon hasil dan daftar konflik. Mode lama dengan tiga argumen tidak memberi hasil yang setara. |
| Ringkasan hari ini | [`log --since-as-filter`](https://git-scm.com/docs/git-log/2.38.0) tetap menelusuri riwayat jika waktu commit tidak berurutan. |
| Daftar worktree | [`worktree list --porcelain -z`](https://git-scm.com/docs/git-worktree/2.38.0) memisahkan path dengan NUL agar nama yang mengandung baris baru tetap utuh. |
| Branch yang sedang dipakai | `for-each-ref` dengan `%(worktreepath)` memeriksa ulang pemilik branch tanpa bergantung pada bahasa pesan galat Git. |
| Fetch otomatis | `fetch --no-write-fetch-head` mempertahankan `FETCH_HEAD` milik pengguna. |
| Stage banyak path | `--pathspec-from-file=- --pathspec-file-nul` menjaga batas antarpath tanpa bergantung pada panjang baris perintah. |

CI menjalankan tes core dengan Git bawaan runner dan kemudian dengan
[Git 2.38.0](../scripts/test-minimum-git.sh) di macOS, Windows dan Linux.
Skrip memeriksa checksum arsip sebelum memasang Git ke folder sementara.
Jalankan `cargo test --locked -p gitok-core --no-fail-fast` untuk menguji
versi Git yang tersedia di PATH.

## Dev dan production

Build biasa, termasuk `--release`, selalu menjadi **Gitok Dev**. Hanya
skrip paket di `scripts/` yang menyalakan fitur `production`. Periksa varian
sebuah program dengan:

```sh
cargo run -p gitok-app -- --version
```

Pengaturannya juga terpisah. Lokasinya:

| OS | Gitok | Gitok Dev |
| --- | --- | --- |
| macOS | `~/Library/Application Support/local.gitok` | `~/Library/Application Support/local.gitok.dev` |
| Windows | `%APPDATA%\Gitok` | `%APPDATA%\Gitok Dev` |
| Linux | `~/.config/gitok` | `~/.config/gitok-dev` |

Format `settings.json` memakai `schema_version` bernilai `1`. Gitok membaca
berkas tanpa penanda sebagai versi 0 dan mempertahankan kolom tambahan.
Migrasi ditulis saat pengaturan disimpan. Versi lebih baru memerlukan Gitok
yang mendukungnya dan tidak ditimpa.

Saat pertama menyimpan, Gitok membuat `settings.json.bak` berisi pengaturan
yang sama. Pada penyimpanan berikutnya, Gitok menyalin berkas utama yang valid
ke cadangan sebelum mengganti berkas utama. Setiap berkas ditulis secara atomik.
Jika JSON utama rusak, Gitok membaca cadangan yang valid dan mempertahankannya
saat memulihkan berkas utama. Jika berkas utama tidak ada, Gitok memulai
dengan pengaturan bawaan. Paket portable menggunakan folder `data` di samping
program.

Jalankan tes migrasi dengan folder sementara di kedua kanal.

```sh
cargo test -p gitok-app --locked --bin gitok settings::format
cargo test -p gitok-app --locked --bin gitok --features production settings::format
```

Gitok Dev tidak mengecek versi baru. Untuk mencoba penandanya, arahkan ke repo
yang punya tag seperti `v9.9.9`:

```sh
GITOK_UPDATE_REPOSITORY=/path/ke/repo cargo run -p gitok-app
```

## Masalah umum

**`rustc` terlalu lama.** Jalankan `rustup update stable`.

**Kompilasi gagal karena disk penuh.** Folder `target` bisa mencapai puluhan GB
setelah beberapa kali ganti target. `cargo clean` aman dijalankan.

**macOS: Git LFS atau hook gagal, padahal di terminal berhasil.** Aplikasi yang
dibuka dari Finder tidak mewarisi `PATH` terminal, jadi Gitok menanyakannya pada
shell Anda. Pastikan `PATH` diatur di berkas yang dibaca shell login, dan shell
itu selesai dimuat dalam lima detik.

**Auto Commit tidak menemukan agent yang sudah terpasang.** Periksa
[lokasi CLI di Settings](instalasi.md#agent-ai-opsional). Jika pencarian
gagal saat aplikasi dibuka dari desktop macOS atau Linux di luar Flatpak,
Gitok meminta PATH terbaru dari shell login. Aplikasi yang dibuka dari
terminal memakai PATH saat peluncuran.

**Fetch atau push gagal tanpa meminta password.** Gitok tidak punya terminal untuk
bertanya. Siapkan SSH agent atau credential helper lebih dulu.

**Windows: `link.exe` tidak ditemukan.** Komponen *Desktop development with C++* di
Visual Studio Build Tools belum terpasang.

**Windows: `Filename too long`.** Git membatasi path sampai 260 karakter kecuali
diizinkan: `git config --global core.longpaths true`.

**Linux: galat `xkbcommon` atau `fontconfig` saat menautkan.** Paket `-dev` di
bagian [persiapan](#persiapan) belum terpasang.

### Uji integrasi GitLab

Tes adapter memakai `glab` tiruan di Unix. Tes jendela memakai repo
sementara dan provider simulasi. Keduanya berjalan tanpa akun GitLab.

```sh
cargo test --locked -p gitok-core --test gitlab
GITOK_CHECK_GITLAB=1 cargo test --locked -p gitok-app --test flows -- run
```

Untuk pemeriksaan langsung, pilih proyek yang diizinkan pada GitLab.com
atau server sendiri sesuai [panduan instalasi](instalasi.md#gitlab-cli-opsional).
Bandingkan judul, komentar, diff, reviewer dan pipeline dengan halaman
proyek. Periksa juga issue dan MR bernomor sama serta perpindahan akun.

### Uji baca GitHub langsung

Gunakan akun `gh` yang sudah masuk dan pilih repo yang diizinkan. Tes ini dilewati dalam pengujian rutin. Untuk menguji paginasi, gunakan repo dengan lebih dari 25 issue terbuka dan setidaknya satu PR terbuka.

```sh
GITOK_TEST_GITHUB_REPO=cli/cli cargo test --locked -p gitok-core --test hosting_live -- --ignored --nocapture
```

Ulangi dengan `owner/repo` privat yang diizinkan. Tes membaca daftar issue dan PR, halaman issue berikutnya bila ada, diskusi pertama dari masing-masing daftar, dan Merge Queue cabang default. Tes memeriksa konsistensi akun dan pemisahan nomor issue dari PR. Keluaran hanya menampilkan jumlah entri halaman pertama. Nilai `None` berarti antrean tidak tersedia.

### Panduan pesan commit

Di **Changes → Guided message**, pilih template untuk draf manual atau hasil Auto Commit. Batas awal judul adalah 72 karakter, termasuk awalan dan scope. Pratinjau menunjukkan seluruh pesan yang akan masuk ke draf.

| Template | Contoh judul |
| --- | --- |
| **Conventional (czg)** · pilihan awal | `fix(api): handle expired tokens` |
| **Gitmoji** | `🐛 (api): handle expired tokens` |
| **Plain** | `handle expired tokens` |

Untuk membuat variasi, pilih template asal, buka **Repository template**, lalu isi **Save as a new template**. Kosongkan nama jika ingin mengubah template yang dipilih. Pilih **Back to message** untuk meninjau hasilnya. **Remove template** hanya tersedia untuk salinan bernama.

Pada template Conventional, coba tipe `feat ✨, fix, docs`, scope `api, web`, dan alias `release = feat(api): publish release`. Untuk Gitmoji, gunakan emoji berbeda untuk tiap tipe, misalnya `feat ✨, fix 🐛`. Alias hanya mengubah judul. Pola branch `^feat/([0-9]+)-` dengan awalan `PROJ-` menawarkan `Refs: PROJ-42` untuk branch `feat/42-login`. Pilih saran untuk memasukkannya ke footer yang dapat disunting.

**Use message** memperbarui draf dan menyimpan template serta pilihan terakhir secara lokal untuk repo tersebut. **Cancel** mempertahankan draf dan pengaturan sebelumnya. Konfigurasi lama tetap tersedia di **Conventional (czg)**. Tombol **Commit** tetap terpisah.

Aktifkan **Use for Auto Commit** untuk menerapkan template terpilih pada saran berikutnya di repo ini. Secara bawaan, Auto Commit mengikuti format global di **Settings → Commit message preferences**. Bahasa dan instruksi global tetap berlaku. Gitok menerapkan format secara lokal pada hasil agent. Jika tipe yang diusulkan tidak ada di template, Gitok memakai `chore` atau tipe pertama yang tersedia. Periksa pratinjau sebelum commit.

Jalankan `GITOK_CHECK_GUIDE=1 cargo test -p gitok-app --test flows --locked -- run` untuk memeriksa dialog dengan repo sementara.

Di kolom pencarian GitHub, ketik `#`, `#123`, atau `#judul`. Gitok mencari hingga sepuluh hasil dari sumber yang dipilih di Remotes. Hanya isi kolom pencarian yang dipakai untuk kueri. Tanpa akses GitHub, masukkan referensi manual ke footer, misalnya `Refs: owner/repo#123, PROJ-42`.

Pilih **Refs** untuk menyebut issue atau PR. **Fixes**, **Closes**, dan **Resolves** hanya tersedia untuk issue. [GitHub menutup issue ketika commit masuk ke branch default](https://docs.github.com/en/issues/tracking-your-work-with-issues/using-issues/linking-a-pull-request-to-an-issue). Auto Commit mempertahankan pilihan di blok footer. Jika usulan baru menyertakan perintah penutupan yang bertentangan di luar footer, Gitok mempertahankan draf lama agar bisa ditinjau.

### Branch dari issue

Di detail issue, pilih **Create branch from issue**, repo tujuan yang terbuka, dan branch asal. Sunting nama lalu pilih **Create and switch locally**. Gitok tidak melakukan push. **Guided message** menawarkan referensi lengkap seperti `Refs: org/upstream#123` walaupun branch dibuat di fork. Pemetaan disimpan di pengaturan lokal per path repo dan nama branch. Penggantian nama dan penghapusan melalui Gitok memperbarui pemetaan. Bila branch dihapus lalu dibuat lagi di luar Gitok, periksa kembali saran sebelum menggunakannya.

Tes `GITOK_CHECK_GUIDE=1` mencakup dua repo dengan nomor issue sama. Uji Git terpisah dapat dijalankan dengan `cargo test --locked -p gitok-core --test branches issue_branch`.

### Selective Stash

Di Changes, buka menu konteks file yang belum di-stage lalu pilih **Stash unstaged file**. Untuk sebagian isi file, buka menu konteks hunk dan pilih **Stash this hunk**, atau pilih baris lewat **Lines → Stash lines**. Tinjau pilihan kemudian tekan **Stash selection**. Perubahan yang sudah di-stage tetap di index. File baru disimpan di stash sebelum dipindah ke tempat sampah sistem.

Gitok menggunakan index sementara dan menyimpan stash lokal sebelum mengubah folder kerja. Untuk seleksi parsial, commit dasar dapat memuat sisa isi file yang tidak dipilih. Diff stash hanya menunjukkan pilihan. Bila baris lain di file masih berubah, Gitok hanya memulihkan langsung jika isi file cocok dengan dasar seleksi. Jalankan `cargo test --locked -p gitok-core --test stashes` dan `GITOK_CHECK_LINES=1 cargo test --locked -p gitok-app --test flows -- run`.

### Pencarian riwayat

Di **Find commits**, cari pesan atau hash seperti biasa, atau gabungkan filter berikut.

- `author:"Jane Doe" since:2026-01-01 until:2026-12-31` membatasi penulis dan tanggal commit menurut waktu lokal.
- `branch:topic path:"src/login form.rs"` membatasi riwayat ke branch lokal atau remote dan path literal tanpa checkout.
- `-S"old text"` mencari perubahan jumlah kemunculan teks. `-G"^fn login"` mencari pola pada baris yang ditambahkan atau dihapus. Gunakan salah satu dalam satu kueri.

Hasil dengan filter path atau isi membuka diff file pertama yang cocok. Ulangi tes dengan `cargo test --locked -p gitok-core --test search` dan `GITOK_CHECK_SEARCH=1 cargo test --locked -p gitok-app --test flows -- run`.

### Edit history

Urutan pratinjau berjalan dari atas ke bawah. **Pick** mempertahankan commit. **Squash** menggabungkan perubahan dan pesan dengan commit sebelumnya. **Fixup** menyimpan pesan sebelumnya saja. **Reword** membuka pesan lengkap untuk disunting. **Edit** menghentikan rebase agar commit dapat diamend sebelum **Continue**. Gunakan **Abort** untuk kembali ke kondisi awal.

**Autosquash** menyusun ulang daftar dari urutan awal berdasarkan awalan `fixup!` dan `squash!`. Target harus cocok dengan satu judul sebelumnya atau awalan hash minimal empat digit. Tinjau lagi seluruh urutan dan peringatan publikasi sebelum menjalankan rebase. Jika rebase berhenti, gunakan **Continue** dari Gitok agar perubahan pesan berikutnya diterapkan.

Jalankan `cargo test --locked -p gitok-core --test replay` serta `GITOK_CHECK_REPLAY=1 cargo test --locked -p gitok-app --test flows -- run` di repo uji.

### Branch cleanup

Di Branches, pilih **Branch cleanup**. Gitok membandingkan branch lokal dengan branch aktif, menandai upstream yang tidak ditemukan dan commit terakhir yang berumur minimal 90 hari. Waktu fetch berasal dari `FETCH_HEAD` worktree ini. Jika data lama, lakukan fetch dahulu. Daftar menampilkan hingga lima commit yang belum masuk branch acuan.

Gitok mengecualikan branch aktif, branch di worktree lain, serta `main`, `master`, `develop` dan `production`. Gunakan `git config --local --add gitok.protectedBranch 'release/*'` untuk menambahkan pengecualian berdasarkan awalan. Nama persis juga didukung. Pengecualian berlaku di Branch cleanup dan tidak membaca aturan proteksi GitHub.

Hanya branch yang sudah tergabung dapat dipilih lewat **Review deletion** dan **Delete local branch**. Gitok memeriksa ulang tip dan acuan sebelum memakai `git branch --delete`, tanpa force atau penghapusan remote. Uji dengan `GITOK_CHECK_CLEANUP=1 cargo test --locked -p gitok-app --test flows -- run`.
