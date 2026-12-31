# Arsitektur

Halaman ini menjelaskan siapa memiliki apa, dan cara menambah operasi baru.
Alasan di balik pilihannya ada di [keputusan arsitektur](keputusan.md).

## Batas kedua crate

| | `gitok-core` | `gitok-app` |
| --- | --- | --- |
| Tahu tentang | Git, repo, dan file | Jendela, pengguna, dan antrean |
| Tidak tahu tentang | GPUI, antrean, repo yang sedang dilihat | Perintah Git dan bentuk keluarannya |
| Melindungi pekerjaan dengan | Pemeriksaan ulang tepat sebelum bertindak | Menolak tindakan yang belum boleh |

Fungsi di core memblokir, jadi aplikasi selalu memanggilnya dari thread latar
belakang. Yang membutuhkan OS diberikan dari luar, seperti pemindah ke Trash.

Kode khusus OS di core hanya ada di [paths.rs](../crates/gitok-core/src/paths.rs)
untuk nama file dan [environment.rs](../crates/gitok-core/src/environment.rs)
untuk menjalankan proses. Di aplikasi, semuanya ada di
[platform](../crates/gitok-app/src/platform).

## Ketersediaan Git

[GitCheck](../crates/gitok-app/src/app/git_check.rs) menyimpan hasil
pemeriksaan program per jendela. Saat Git belum tersedia, jendela tetap
menyimpan pilihan repo dan draf. Pembacaan repo dan Auto Fetch menunggu
program terverifikasi. Saat pemeriksaan berhasil, aplikasi membaca ulang
proyek aktif tanpa memasukkan kembali operasi tulis ke antrean.

Saat proses Git gagal, [diagnostics](../crates/gitok-core/src/git/diagnostics.rs)
menyamarkan pola kredensial dan direktori pengguna sebelum membentuk
`GitError::Failed`. Keluaran yang berhasil tetap berupa byte asli agar nama
file dan isi blob tidak berubah. Riwayat Activity hanya menyimpan ringkasan.

## Diagnosis operasi yang terhenti

Di [health.rs](../crates/gitok-core/src/health.rs), buat `OperationContext`
saat pengguna menyetujui operasi. Sertakan tujuan eksplisit untuk **Push once**.
Jalankan `diagnose` di luar thread UI agar pembacaan status tidak menahan
jendela. Diagnosis memeriksa identitas worktree, operasi aktif, konflik, kunci
index, HEAD dan upstream. Perubahan tab tidak mengubah repo yang diperiksa.

`CommandResult::Blocked` berarti pemeriksaan awal menghentikan operasi.
Kegagalan proses saja belum memastikan hasilnya. Untuk penulisan beberapa
file, `GitError::WriteFailed` membawa jumlah file yang selesai, tersisa
dan belum terverifikasi. Gunakan `outcome` untuk langkah terakhir dan
`overall()` untuk rangkaian yang sudah menyelesaikan beberapa langkah.
Hanya `check_push` yang menanyakan hasil ke server. Keduanya tidak
mengulangi operasi tulis. Contoh ada di [tes diagnosis](../crates/gitok-core/tests/health.rs).

## Pemilik keadaan

`Gitok` di [app.rs](../crates/gitok-app/src/app.rs) menyatukan bagian-bagian ini.
Isinya hanya terlihat oleh modul di bawah `app`, dan setiap bagian hanya bisa
diubah lewat fungsinya sendiri.

| Bagian | Isi |
| --- | --- |
| [project.rs](../crates/gitok-app/src/app/project.rs) | Folder yang dibuka, dan status semua repo di dalamnya |
| [navigation.rs](../crates/gitok-app/src/app/navigation.rs) | Repo dan tab yang dilihat, beserta daftar, diff, dan commit yang terbuka |
| [drafts.rs](../crates/gitok-app/src/app/drafts.rs) | Pesan commit yang sedang ditulis di setiap repo |
| [queue.rs](../crates/gitok-app/src/app/queue.rs) | Tindakan yang berjalan dan yang menunggu |
| [watching.rs](../crates/gitok-app/src/app/watching.rs) | Pengawas proyek, yang membaca ulang saat ada yang berubah dari luar |
| [fetching.rs](../crates/gitok-app/src/app/fetching.rs) | Auto Fetch: repo yang sedang diambil, dan yang terakhir gagal |
| [settings.rs](../crates/gitok-app/src/settings.rs) | Pilihan pengguna, disimpan di folder konfigurasi milik kanalnya |
| [projects.rs](../crates/gitok-app/src/projects.rs) | Workspace bernama, proyek terakhir, dan favorit di `projects.json`. Tampil di [chooser.rs](../crates/gitok-app/src/app/chooser.rs) |
| [outside.rs](../crates/gitok-app/src/app/outside.rs) | Terminal dan editor yang terpasang. Cara membukanya di setiap OS ada di [programs.rs](../crates/gitok-app/src/platform/programs.rs) |
| [palette.rs](../crates/gitok-app/src/app/palette.rs) | Daftar tindakan di Command Palette dan [pencarian](../crates/gitok-app/src/app/palette/search.rs) di repo terpilih |
| [notice.rs](../crates/gitok-app/src/app/notice.rs) | Masalah atau hasil terakhir, beserta pilihan untuk melanjutkan |

**Isi tab ikut dibuang saat berpindah.** Yang hanya berlaku di satu tab disimpan
di dalam `Tab`, termasuk task yang membacanya. GPUI tidak melanjutkan task yang
sudah dibuang, jadi hasil yang terlambat tidak pernah muncul di tempat lain.
Jangan memakai `detach` untuk pembacaan yang hasilnya ditampilkan di tab.

Selama proyek terbuka, `Navigation` menyimpan posisi daftar, tab, cakupan
History, lebar panel serta path dan area diff Changes per repo. Saat kembali,
`restore_layout` membuat ulang panel memakai lebar pilihan pengguna dan
memeriksa file terhadap status repo. Hasil Git, task, dan fokus dari tab
lama tidak disimpan. Membuka proyek lain mengganti seluruh `Navigation`.

[Trail](../crates/gitok-app/src/app/navigation/trail.rs) menyimpan hingga
100 kunjungan. Navigasi kembali membaca ulang target. Stash dibuka pada
daftarnya karena nomor stash dapat digunakan ulang.
[Comparison](../crates/gitok-core/src/compare.rs) menerjemahkan kedua revisi
menjadi hash commit sekali saat perbandingan dibuat. Daftar, diff teks,
dan gambar memakai pasangan yang sama walaupun branch berpindah.
Untuk submodule, `git ls-tree` membaca gitlink di masing-masing revisi
induk. Pasangan hash itu menjadi rentang baru di repo anak. Tombol
perbandingan di pratinjau Sync memakai hash yang direkam rencana dan
tidak tersedia untuk commit yang masih harus dibuat.

## Teks antarmuka

Gitok memakai satu [katalog Inggris](../crates/gitok-app/src/i18n/en.rs)
yang dipilih saat kompilasi. Pilihan bahasa pesan commit hanya berlaku
untuk pesan yang dibuat. Gunakan konstanta untuk label tetap dan fungsi
untuk kalimat yang memuat data. Misalnya, [Code Review](../crates/gitok-app/src/app/code_review.rs)
meneruskan `Scope` ke [review_scope](../crates/gitok-app/src/i18n/en/agents.rs)
agar katalog bisa menjelaskan perubahan mana yang dikirim ke agent.

Pisahkan ID kontrol, argumen Git, dan nilai tersimpan dari label. Saat
memulihkan sesi, [kunci operasi](../crates/gitok-app/src/i18n/job_keys.rs)
tetap sama meski [teks tampilan](../crates/gitok-app/src/i18n/en/jobs.rs)
berubah. Gunakan `Action::name()` untuk mencocokkan operasi dan
`Action::label()` untuk menampilkannya.

Tes unit katalog memeriksa tanggal UTC, angka, bentuk jamak, dan Unicode.
Untuk menguji tab dengan label panjang di jendela sempit, jalankan
`GITOK_CHECK_I18N=1 cargo test --locked -p gitok-app --test flows -- run`.

## Tampilan dan diff

[Settings](../crates/gitok-app/src/settings.rs) menyimpan tema, ukuran teks,
mode diff, dan lebar kedua panel. Lebar disimpan setelah `ResizablePanelEvent`
dan dibatasi sesuai rentang panel saat dibaca. [Tema](../crates/gitok-app/src/theme.rs)
menerapkan ukuran dasar setelah palet dimuat, termasuk saat sistem berganti tema.

[All Changes](../crates/gitok-app/src/app/all_changes.rs) memakai status
workspace yang sudah dimuat. Setiap baris menyimpan akar repo, branch,
sisi diff dan perubahan file. Daftar dibangun ulang setelah status workspace,
grup sidebar atau pengelompokan berubah. Saat pengguna memilih file, navigasi
mengganti repo aktif sambil mempertahankan filter dan posisi daftar.
Antrean memeriksa kembali akar repo, branch dan HEAD sebelum stage,
unstage atau commit. Commit juga membandingkan daftar perubahan staged
dengan yang ditinjau. Operasi berhenti jika acuannya berubah.

[OpenedFile](../crates/gitok-app/src/app/diff.rs) memiliki satu `DiffState`.
Beralih antara satu dan dua kolom memakai patch dan hunk yang sama.
Full Screen memakai kembali state ini dan memulihkan baris teratas setelah
lebar tampilan stabil. Perbandingan kata dibatasi hingga 4096 byte per baris.
GPUI Kit memakai fitur `syntect` untuk pewarnaan. `DiffOptions` hanya mengubah
pembacaan pratinjau. Selama filter aktif atau patch asli masih dimuat ulang,
tindakan stage, unstage dan discard terhadap file itu diblokir.
[Pencarian](../crates/gitok-app/src/app/diff/find.rs) mengikuti urutan baris
patch, dengan paling banyak 1.000 sorotan dan 80 bagian peta mini.

[Pemilih baris](../crates/gitok-app/src/app/diff/lines.rs) menyimpan pilihan
untuk setiap penambahan dan penghapusan dalam satu hunk. Sebelum mengubah
index, [hunk.rs](../crates/gitok-core/src/hunk.rs) membandingkan patch Git
terbaru dengan salinan yang ditinjau. Jika keduanya berbeda, operasi berhenti.
Setiap blok penggantian memasangkan baris sesuai urutannya. Penanda akhir
file tetap melekat pada baris asalnya. Perubahan diterapkan melalui
`git apply --cached`, dengan `--reverse` untuk unstage.

[Review](../crates/gitok-app/src/app/diff/review.rs) menyimpan sampai 1.000
penanda di pengaturan lokal. Kuncinya memuat repo, path, jenis tampilan,
dan hash acuan. Untuk Changes, penanda mengikuti snapshot status Git,
termasuk hash index, waktu modifikasi dan ukuran file. Mengubah waktu
modifikasi saja bisa meminta review ulang. Penanda tidak menyimpan isi file.

Filter grafik memilih titik awal dari daftar ref sebelum paginasi
`git log --stdin`. Hanya hash dari Git dan HEAD terlepas yang dikirim.
Ref yang disembunyikan tidak menghapus riwayat bersama dari cabang lain.
Untuk gambar, [versions.rs](../crates/gitok-core/src/versions.rs) membaca kedua
versi dari Git atau folder kerja sesuai sumber diff, termasuk parent ketiga
untuk file baru di stash. [Dekoder](../crates/gitok-app/src/app/diff/images.rs)
memeriksa format dan membatasi ukuran gambar di thread latar. Tekstur dilepas
saat perbandingan diganti atau ditutup. File teks berekstensi gambar, misalnya
pointer Git LFS, tetap memakai diff teks.

## Grafik commit dan riwayat file

[History](../crates/gitok-core/src/history.rs) membaca commit dalam urutan
topologis agar anak tampil sebelum induknya. [Grafik](../crates/gitok-app/src/app/history/graph.rs)
menetapkan kolom berdasarkan hash induk yang belum ditemui. Kolom bebas bisa
dipakai lagi. Menambah halaman mempertahankan posisi simpul selama referensi
Git tetap sama. Tiap kolom menyimpan rentang baris yang dilintasi. Hanya jalur
dan baris yang terlihat yang digambar.

[Riwayat file](../crates/gitok-core/src/file_history.rs) memakai hash lengkap
sebagai titik awal. Setiap revisi menyimpan nama file saat itu dan nama
sebelumnya dari `git log --follow --raw -z`. Panel diff memakai pasangan
commit dan perubahan tersebut. [Tab](../crates/gitok-app/src/app/file_history.rs)
menyimpan pilihan revisi selama Blame dan detail commit terbuka. Blame
membaca blob teks sampai 4 MiB dan membatasi keluaran Git sampai 16 MiB.
Baris dengan commit yang sama berbagi hash dan nama penulis.

[Activity](../crates/gitok-app/src/app/activity.rs) menyimpan 200 hasil
pekerjaan terakhir dalam memori jendela. Setiap langkah Smart Sync dicatat
terpisah. Sebelum menghapus branch lokal, Gitok membaca commit ujungnya
karena Git dapat menghapus reflog branch itu. [Pemulihan](../crates/gitok-core/src/recovery.rs)
memakai hash lengkap dan membuat branch baru tanpa checkout. Pesan mentah
reflog tidak ditampilkan karena bisa berisi URL berkredensial.

## Berpindah proyek

[Susunan sidebar](../crates/gitok-app/src/app/repositories/layout.rs) disimpan
di `sidebar.json`. Grup mengikuti root dan pin merujuk ke path repo.
[Dialog target](../crates/gitok-app/src/app/targets.rs) memakai urutan operasi
workspace, sehingga pin tidak menambah pekerjaan kedua. Saat dikonfirmasi,
daftar target harus masih sama dan pemeriksaan antrean berlaku pada pilihan.

Memilih proyek dari sidebar, membuka folder, atau menyeret folder ke jendela
mengganti proyek aktif dan mencatatnya di **Projects** setelah berhasil dibaca.
Selama jendela terbuka, `Chooser` mengingat repo pilihan berdasarkan akar proyek
yang dilaporkan Git. Membuka worktree secara eksplisit mendahului pilihan itu.
Bila repo pilihan sudah hilang, Gitok menampilkan repo utama. Draf tetap mengikuti
path repo, termasuk bila submodule dibuka sendiri sebagai proyek.

Setiap `Job` membawa akar proyek asal sampai langkah terakhir Sync atau Push All.
Antrean tetap memakai path repo supaya dua cara membuka repo yang sama berbagi
antrean. Sidebar menampilkan pekerjaan di luar daftar repo aktif. Tombol untuk
mengulangi Push All hanya tersedia di proyek asal, setelah statusnya dibaca ulang.

**Clone** dan **Initialize** di Projects membuat repo lebih dulu, lewat
[setup.rs](../crates/gitok-app/src/app/setup.rs) dan antrean `Kind::Create`.
Baru setelah Git berhasil, path itu dibuka dan dicatat di **Projects**.

## Workspace bernama

[Dialog workspace](../crates/gitok-app/src/app/workspaces.rs) menyimpan
pilihan sementara. [Pemindaian](../crates/gitok-core/src/discovery.rs)
berjalan di latar belakang dan berhenti di batas worktree. Pilihan manual
diselesaikan ke akar Git. Pilihan hasil pemindaian baru masuk setelah dicentang.
Saat menyimpan, Gitok membaca ulang `projects.json` dan membandingkan entri
dengan salinan yang dibuka editor. File diganti secara atomik. Nama workspace
terakhir disimpan terpisah dari daftar proyek biasa agar favorit tetap utuh.

[`Workspace::open_many`](../crates/gitok-core/src/workspace.rs) membaca induk
lebih dahulu dan menggabungkan repo berdasarkan path. Kegagalan pada satu
anggota menjadi `RepoState::Failed` pada barisnya. Operasi dan tab Worktrees
memakai `root_for` untuk mencari akar pemilik setiap repo. [Ringkasan
sidebar](../crates/gitok-app/src/app/repositories.rs) dihitung di latar belakang
bersama status. Tampilan berbagi hasilnya lewat `Arc` sehingga tidak perlu
menyalin semua perubahan setiap kali menggambar.

## Perjalanan sebuah tindakan

1. Tombol atau pintasan membuat sebuah `Action` dan memanggil `act`.
2. `refusal_of` mencari alasan untuk menolak. Tombol memanggil fungsi yang sama
   saat digambar, jadi tombol yang redup dan tindakan yang ditolak selalu sepakat.
3. Antrean menaruhnya di satu jalur. Bila jalurnya kosong, ia langsung berjalan.
4. Core memeriksa ulang keadaan repo, lalu menjalankan Git.
5. `finish` memperbarui antrean, lalu membereskan masukan, menampilkan hasil atau
   masalahnya, dan membaca ulang proyek.

Keterangan proses baru muncul setelah `QUIET`, supaya yang selesai dalam sekejap
tidak berkedip. Hasilnya menggantikan keterangan itu di tempat yang sama.
Setiap `Done` memiliki pengatur waktu sendiri. Mengganti hasil membatalkan
pengatur waktu sebelumnya supaya kabar baru tetap terlihat selama empat detik.

Command Palette memakai `refusal_of` dan antrean yang sama dengan tombol.
Dialog menyimpan path repo asal dan mengabaikan pilihan yang sudah berganti
repo atau kueri. Daftar file dibaca sekali setiap membuka **Find files**.
Pencarian commit menunggu jeda ketikan 150 ms sebelum memanggil Git.
Keduanya memakai [search.rs](../crates/gitok-core/src/search.rs) di thread latar.

Alasan penolakan datang dari dua tempat:
[queue.rs](../crates/gitok-app/src/app/queue.rs) untuk tindakan lain yang belum
selesai, dan [rules.rs](../crates/gitok-app/src/app/rules.rs) untuk keadaan repo
dan isi tindakannya.

## Aturan antrean

[Kunci operasi](../crates/gitok-app/src/app/queue/locks.rs) memakai file
di folder `locks` profil pengaturan. Kunci sistem operasi berlaku untuk
worktree yang sama di semua jendela dan proses Gitok dengan profil itu.
Stage tetap dapat berjalan selama push. Smart Sync memegang semua kunci
hingga langkah terakhir. Jika satu kunci tidak tersedia, lepaskan yang
sudah didapat dan batalkan sebelum menulis. File kosong sengaja dipertahankan
agar jendela lain memakai file yang sama. Git dari terminal atau profil lain
tetap memerlukan pemeriksaan ulang oleh core.

Setiap repo punya empat jalur. Dalam satu jalur, tindakan berjalan satu per satu
sesuai urutan klik. Jalur dan repo yang berbeda tidak saling menunggu.

| Jalur | Tindakan |
| --- | --- |
| `Files` | Stage, unstage, discard, commit, amend, undo, ganti branch, submodule, stash, pull, clone, init, konfigurasi remote |
| `Remote` | Fetch dan push |
| `Worktrees` | Membuat dan menghapus worktree |
| `Message` | Menulis pesan untuk Auto Commit |

- Yang bergantung pada HEAD menunggu sampai HEAD berhenti berpindah. Misalnya,
  push ditolak selama commit berjalan, dan sesudahnya sampai repo itu selesai
  dibaca ulang.
- Sebuah tindakan bisa menghasilkan langkah berikutnya (`Finished::then`), seperti
  push setelah pull pada Sync. Langkah itu mewarisi waktu mulai permintaannya.
- Bila satu tindakan gagal, yang menunggunya di jalur `Files` dibatalkan dan
  disebutkan. Commit tidak boleh berjalan setelah stage yang gagal.
- Push All mencatat branch dan commit setiap repo saat ditekan, mengirim
  submodule terdalam lebih dulu, dan berhenti bila ada yang gagal atau berubah.
- [PushTarget](../crates/gitok-core/src/remote.rs) juga menyimpan penanda
  konfigurasi push yang dibuat saat membaca status. Gitok membandingkannya
  lagi sebelum menjalankan Push. Penanda hanya berlaku dalam proses aktif.
  Perubahan remote lain juga dapat memerlukan tinjauan ulang.
  [Resolusi tujuan](../crates/gitok-core/src/remote/destination.rs) menentukan
  remote, ref branch, alamat yang disamarkan dan penanda alamat efektif.
  Push memakai satu refspec eksplisit dari hash yang ditinjau. Pilihan
  sekali kirim hanya ada di target. Pilihan tersimpan menggunakan kunci
  lokal `branch.<nama>.gitokPushTo` berisi nama remote dan branch.
  `Branch::ahead` tetap terhadap upstream dan `Branch::outgoing` terhadap
  tujuan Push. Nilai `None` menunjukkan hitungan belum tersedia.
- [Check remote](../crates/gitok-app/src/app/push_check.rs) memakai
  `ls-remote` dengan batas waktu 30 detik dan memeriksa hubungan commit
  secara lokal. Hasil lama diabaikan jika pesan sudah berganti.
- [Identitas efektif](../crates/gitok-core/src/status.rs) dibaca dari
  `GIT_AUTHOR_IDENT` dan `GIT_COMMITTER_IDENT` melalui `git var`.
  Waktu dan zona waktu dibuang sebelum membandingkan hasil. Acuan disimpan
  di Settings berdasarkan nama workspace atau akar proyek. Pekerjaan commit
  membawa identitas yang ditinjau agar dapat diperiksa lagi setelah
  memperoleh kunci repo.
- Hanya tindakan yang aman dihentikan yang bisa dibatalkan: fetch, push, pull
  sebelum file berubah, clone, dan commit di macOS dan Linux.
- `Kind::Create` (clone dan init) menunggu semua jalur path tujuannya kosong
  dan tidak saling berjalan dengan operasi lain. Tujuannya belum menjadi proyek
  sampai Git berhasil.
- `Kind::Config` memerlukan semua jalur repo kosong, termasuk giliran Push All.
  Auto Fetch yang berjalan di repo itu diminta berhenti. Setelah konfigurasi
  berubah, push menunggu pembacaan ulang status dan upstream.

Semua aturan bergantung pada `Kind`, bukan pada tindakannya satu per satu.

## Smart Submodule Sync

[Dialog](../crates/gitok-app/src/app/submodule_sync.rs) membaca ulang satu
induk beserta semua submodule-nya di latar belakang. Induk ditentukan lewat
`Workspace::root_for` saat dialog dibuka. Repo independen lain di workspace
tidak ikut. [Core](../crates/gitok-core/src/submodule_sync.rs) menyusun langkah
dari repo terdalam. Jika repo tengah akan membuat commit pointer, induknya
juga mendapat langkah untuk mencatat hash baru itu.

`Kind::SmartSync` memakai jalur `Files`. Setiap langkah memegang rencana yang
sama. Selama rencana berjalan, antrean dan Auto Fetch menunggu di semua repo
yang terlibat. Sebelum langkah pertama, `SyncPlan::verify` memeriksa seluruh
target. Setiap langkah memeriksa kembali repo yang akan diubah, termasuk
branch, HEAD, konfigurasi tujuan push, dan pointer terkait.

Gitok memakai `git commit --only` dengan path literal. Sesudahnya, Gitok
memeriksa induk commit dan seluruh perubahan gitlink. Hanya hash yang lolos
pemeriksaan yang bisa dikirim atau dicatat di tingkat berikutnya. Push
memakai hash dan ref tujuan eksplisit, tanpa force. Pemeriksaan dan operasi
Git tetap merupakan proses terpisah. Proses lain bisa mengubah repo di
antara keduanya.

Saat gagal atau dihentikan, antrean tidak menjadwalkan langkah berikutnya.
Commit yang sedang ditulis dibiarkan selesai. Dialog mempertahankan laporan
sampai pengguna menutupnya atau meminta pratinjau baru. Persetujuan sebelumnya
tidak berlaku untuk rencana baru.

## GitHub

[HostingProvider](../crates/gitok-core/src/hosting.rs) mengembalikan halaman
berisi data, akun dan kursor lanjutan. [GitHubProvider](../crates/gitok-core/src/hosting/github.rs)
menjalankan `gh api` untuk github.com dengan batas waktu 30 detik.
GraphQL memisahkan Issues dan pull request. Koneksi mergeQueue menyatakan
antrean per branch. Nilai null berarti data tidak tersedia. Diff memakai
REST dengan header versi 2026-03-10. Karena diff tidak membawa identitas
akun, adapter membandingkan viewer sebelum dan sesudah membacanya.

[Dialog](../crates/gitok-app/src/app/hosting.rs) mengikat hasil pada path
repo, remote, nama proyek GitHub, akun dan urutan permintaan. Memilih
halaman lain membatalkan penerapan hasil lama. Menutup dialog membatalkan
proses yang masih berjalan. Hanya nama remote dan owner/repo disimpan
di pengaturan. Token tetap dikelola oleh GitHub CLI. Pesan kesalahan
berasal dari kategori tetap agar keluaran mentah tidak tampil.

## GitLab

[GitLabProvider](../crates/gitok-core/src/hosting/gitlab.rs) memakai
`glab api` pada host yang dipilih di Remotes. Gitok menyimpan nama remote
dan URL HTTPS proyek tanpa kredensial. Sumber GitHub lama tetap memakai
`owner/repo`. Perubahan host, subgroup, atau proyek membatalkan kecocokan
sumber. Pemilihan ini tidak menulis konfigurasi Git.

GraphQL membaca akun dan satu halaman data per permintaan. Issue dan MR
memiliki penomoran terpisah sehingga panel memilih diskusi sesuai tab.
Diff MR memakai REST `raw_diffs` dengan path proyek yang dikodekan.
Gitok memeriksa akun sebelum dan sesudah mengambil diff. Hanya GitHub
yang menawarkan Merge Queue, Actions dan peninjauan PR lewat worktree.

## Remote dan pilihan Git

[Remotes](../crates/gitok-app/src/app/remotes.rs) menyamarkan URL yang berisi
kredensial. Saat pengguna menyetujui perubahan atau penghapusan, tindakan
membawa `RemoteEntry` yang ditinjau. [Core](../crates/gitok-core/src/remote.rs)
membaca kembali `git remote -v` dan menolak tindakan bila alamat fetch atau
push sudah berbeda. Pemeriksaan dan penulisan memakai dua proses Git,
sehingga perubahan bersamaan dari proses lain masih mungkin terjadi.

[Settings](../crates/gitok-app/src/app/preferences.rs) memeriksa program
pilihan dengan `--version` di latar belakang. Pemeriksaan ini menjalankan file
yang dipilih pengguna. Path absolut yang berhasil disimpan dipakai oleh
[pembuat perintah Git](../crates/gitok-core/src/git.rs) untuk semua repo.
Antrean harus kosong saat pilihan diterapkan. Pull dan Sync menyimpan strategi
pada saat diminta dan meneruskannya sebagai argumen perintah tanpa mengubah
konfigurasi Git di disk.

### Pemeriksaan sebelum Switch dan Pull

[Switch](../crates/gitok-core/src/branches.rs) dan Pull fast-forward
memakai `git read-tree --dry-run -u -m` untuk memeriksa perubahan pohon
tanpa menulis index atau file. [Pull](../crates/gitok-core/src/remote.rs)
memeriksa ulang setelah Fetch. Bila riwayat bercabang, Gitok mencocokkan
perubahan lokal dengan path yang berubah di sisi upstream sejak leluhur
bersama dan masih berbeda dari HEAD. Git tetap memeriksa keadaan aktual
saat menjalankan perintah. Pull meneruskan `--no-autostash`.

[Review changes](../crates/gitok-app/src/app/notice_problems.rs) hanya
membuka entri dari status repo asal yang cocok dengan path bermasalah.
Jika entri sudah hilang, Gitok membuka Changes tanpa membaca path langsung
dari pesan galat atau menjalankan ulang operasi.

## Perubahan commit terakhir

[Dialog peninjauan](../crates/gitok-app/src/app/revision.rs) memiliki editor
sendiri. [Revision](../crates/gitok-core/src/revision.rs) membaca hash HEAD,
branch, tree index dan keterjangkauan commit dari `refs/remotes`. Dua perbandingan
menjelaskan perubahan yang ditambahkan terhadap HEAD dan hasil akhir terhadap
induk pertama. Commit pertama dibandingkan dengan tree kosong.

`Kind::Rewrite` menunggu semua jalur repo yang sama kosong, termasuk giliran
Push All. Auto Fetch juga memberi jalan. Core memeriksa kembali data yang
disetujui sebelum menjalankan `git commit --amend` atau Undo. Hook dan tanda
tangan commit tetap mengikuti konfigurasi Git.

Undo memakai transaksi `git update-ref --stdin` dengan syarat hash lama cocok.
Transaksi menyimpan `ORIG_HEAD` sekaligus memindahkan HEAD atau, untuk commit
pertama, menghapus ref branch yang aktif. Gitok menolak Undo commit pertama
ketika HEAD terlepas. Induk asli yang tersembunyi di batas shallow clone
mencegah kedua tindakan agar commit itu tidak dianggap sebagai awal riwayat.

## Yang berjalan sendiri

Pengawas dan Auto Fetch tidak diminta pengguna, jadi keduanya tidak boleh terasa.

- Pembacaan ulangnya memakai `refresh_quietly`: tanpa keterangan, tidak menghapus
  pesan yang sedang dibaca, dan tidak menggambar ulang bila hasilnya sama. Bila
  gagal, data lama tetap tampil. Alasannya baru muncul bila percobaan berikutnya
  juga gagal.
- Pengawas menunggu sampai tidak ada tindakan di jalur `Files` dalam proyek aktif
  dan tidak ada Git lain yang memegang `index.lock` di sana.
- Perubahan beruntun digabung, dan jeda sesudahnya mengikuti lamanya membaca. Repo
  yang lambat tidak membuat komputer terus sibuk.
- Auto Fetch berada di luar antrean, supaya tombol tidak ikut redup. Tindakan yang
  memerlukan akses ke ref remote (`Action::blocks_auto_fetch`) menghentikannya lebih dulu di `make_way`.
  Kegagalan berulang memperbarui satu laporan per repo. Push ke fork tidak
  membuktikan bahwa remote Fetch sudah dapat dijangkau.
- [Problems](../crates/gitok-app/src/app/notice_problems.rs) menyimpan galat
  operasi terakhir per repo dan jenis langkah selama proyek terbuka. Menutup
  pesan hanya mengubah tampilan. Operasi yang berhasil membersihkan langkah
  terkait. Untuk Push, tujuannya juga harus cocok. Saat membaca ulang repo,
  Gitok memeriksa keberadaan `index.lock` di latar belakang tanpa menghapusnya.
  Hasil pembacaan lama tidak menghapus masalah yang baru muncul.

Skenario alur mematikan pengawas, supaya urutannya pasti. Yang mengujinya
menyalakannya sendiri.

## Auto Commit

Satu klik menyusun pesan dan memasukkannya ke kotak pesan repo itu. Yang menjalankan
commit tetap pengguna.

1. `Proposal::new` di [proposal.rs](../crates/gitok-core/src/proposal.rs) menghitung
   isi commit-nya tanpa mengubah area stage.
2. Pesannya disusun dari isi itu, oleh Gitok sendiri atau oleh
   [agent](../crates/gitok-core/src/agent.rs).
3. `Drafts::fill` di [drafts.rs](../crates/gitok-app/src/app/drafts.rs) mengganti isi
   kotaknya. Yang diganti bisa dikembalikan dengan Undo. Bila kotaknya berubah selagi
   pesan disusun, tulisan pengguna yang dipertahankan.

Dua langkah pertama adalah satu `Action` di jalur `Message`, jadi stage dan diff tetap
bisa dipakai. Hanya commit di repo yang sama yang menunggu.

Agent yang gagal menghasilkan pemberitahuan dengan dua pilihan: mencoba lagi atau
memakai pesan tanpa AI. Alasannya ada di [keputusan 8 dan 9](keputusan.md).

## Review dan pengelompokan commit

[Review](../crates/gitok-core/src/review.rs) membaca dua versi tetap dari
`Proposal`. Setiap baris yang ditambah atau dihapus mendapat nomor sementara.
Agent mengembalikan nomor dan penjelasan. Gitok mengambil path serta nomor
baris asli dari patch dan memeriksa ulang proposal sebelum menampilkan hasil.
Permintaan dibatalkan ketika dialog ditutup.

[CommitPlan](../crates/gitok-core/src/grouping.rs) mengelompokkan perubahan
staged berdasarkan folder dan jenis file. [Dialog](../crates/gitok-app/src/app/grouping.rs)
menyimpan pilihan file dan pesan per kelompok. Setelah disetujui, satu
`Action::Grouped` di antrean commit menyiapkan urutan tree dengan index
sementara. Gitok memeriksa semua kelompok sebelum commit pertama dan
memeriksa kembali HEAD, branch, serta isi staging sebelum setiap commit.
Git menjalankan hook seperti biasa. Setelah commit, Gitok memeriksa tree
dan induknya. Pembatalan berlaku di antara commit. Commit yang sudah berhasil
tetap berada di riwayat.

## Konflik dan operasi riwayat

[Conflict](../crates/gitok-core/src/conflict.rs) membaca tahap 2 dan 3
dari index serta file kerja. [Editor](../crates/gitok-app/src/app/resolver.rs)
mengikat pratinjau ke hasil suntingan. Sebelum menulis, core memeriksa ulang
isi, tahap konflik, ukuran penanda dan izin file. Penggantian memakai file
sementara di folder yang sama. Staging hanya menyentuh path yang ditinjau.

[Replay](../crates/gitok-core/src/replay.rs) memeriksa ulang status repo,
commit sasaran dan referensi publikasi saat pekerjaan keluar dari antrean.
Rebase menerjemahkan urutan indeks yang valid menjadi perintah pick dan drop
dengan ID commit dari Git. Untuk Continue dan Abort, pratinjau juga mengikat
index, isi file konflik dan metadata operasi Git. [Dialog History](../crates/gitok-app/src/app/replay.rs)
meminta persetujuan tambahan jika referensi remote memuat riwayat tersebut.

## Tugas agent di worktree

[Dialog tugas](../crates/gitok-app/src/app/agent_worktree.rs) memakai
worktree tambahan yang dibuat di tab Worktrees. Persetujuan berlaku untuk
satu file di branch dan commit yang ditampilkan. [Core](../crates/gitok-core/src/agent_worktree.rs)
memeriksa daftar worktree, mode file dan isi blob terhadap file kerja sebelum
memanggil agent tanpa alat di folder sementara. Jawaban berupa isi lengkap
file, tanpa path tujuan dari agent. Setelah memeriksa ulang worktree dan isi
file, Gitok mengganti file melalui file sementara. Hasil tetap di luar staging.
Peninjauan, commit, merge dan penghapusan memakai alur Gitok yang sudah ada.

## Kelancaran

- Gerak baru dibuat di [motion.rs](../crates/gitok-app/src/motion.rs), supaya
  berhenti sendiri dan mengikuti pilihan **Settings → Motion**. Jangan meminta
  gambar baru bila tidak ada yang bergerak.
- Semua yang berjalan saat menggambar atau saat status diterima menahan jendela.
  Status bisa berisi ribuan file, jadi cari lewat indeks, bukan dengan
  mencocokkan setiap file dengan semua file lain.

## Menambah operasi

1. **Core.** Tulis fungsinya di modul yang sesuai di `gitok-core/src`. Periksa
   ulang keadaan yang dilihat pengguna sebelum mengubah apa pun, dan gagal dengan
   pesan yang menyebut langkah berikutnya.
2. **Tes core.** Tambahkan ke `gitok-core/tests` dengan repo Git sementara.
   Sertakan saat gagal di tengah jalan, dan saat repo berubah dari luar.
3. **Antrean.** Tambahkan varian `Action`. Compiler menunjukkan yang harus diisi:
   golongannya (`kind`), cara menjalankannya (`run`), dan sebutannya. Buat `Kind`
   baru hanya bila tidak ada golongan yang aturannya cocok.
4. **Aturan.** Bila bisa ditolak karena keadaan repo atau isinya, tambahkan
   alasannya di `rules.rs` beserta tesnya.
5. **Tampilan.** Buat tombolnya dengan `refusal_of`, dan jalankan lewat `act`.
   Yang tidak bisa dibatalkan harus lewat `confirm`.
6. **Setelah berhasil.** Bila ada masukan yang perlu dikosongkan, tambahkan ke
   `settle` di [operations.rs](../crates/gitok-app/src/app/operations.rs). Bila
   hasilnya tidak langsung terlihat di halaman, sebutkan di `Job::success`.
7. **Alur.** Bila hasilnya bergantung pada urutan klik atau pada repo yang sedang
   dilihat, tambahkan skenario di [flows.rs](../crates/gitok-app/src/app/flows.rs).
   Panggil `draw` untuk setiap tampilan baru. Sebagian galat GPUI, seperti dua gaya
   `hover` pada satu tombol, baru muncul saat jendelanya digambar.
