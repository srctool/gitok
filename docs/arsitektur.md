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

## Tampilan dan diff

[Settings](../crates/gitok-app/src/settings.rs) menyimpan tema, ukuran teks,
mode diff, dan lebar kedua panel. Lebar disimpan setelah `ResizablePanelEvent`
dan dibatasi sesuai rentang panel saat dibaca. [Tema](../crates/gitok-app/src/theme.rs)
menerapkan ukuran dasar setelah palet dimuat, termasuk saat sistem berganti tema.

[OpenedFile](../crates/gitok-app/src/app/diff.rs) memiliki satu `DiffState`.
Beralih antara satu dan dua kolom memakai patch dan hunk yang sama.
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

## Berpindah proyek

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
