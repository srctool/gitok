# Gitok

Git client desktop untuk repo independen dan proyek dengan banyak submodule,
ditulis dengan Rust dan [GPUI](https://github.com/zed-industries/gpui). Buka
satu proyek atau gabungkan beberapa repo dalam workspace bernama.

Yang sudah bisa dilakukan:

- melihat perubahan induk dan setiap submodule, termasuk yang bertingkat;
- stage, unstage, atau discard per file maupun per bagian, lalu commit;
- Auto Commit: satu klik mengisi pesan commit untuk Anda periksa, disusun Gitok
  sendiri atau oleh Claude, OpenCode, atau Hermes yang sudah terpasang;
- fetch, pull, push, sync, dan push semua repo dengan submodule lebih dulu;
- menelusuri riwayat commit, mengganti atau membuat branch;
- memakai worktree dan stash.

## Tampilan

![Gitok menampilkan perubahan repo app beserta submodule packages/ui](docs/images/changes.png)

Perubahan repo induk dan submodule terlihat di satu sidebar. File yang sudah
di-stage dipisahkan dari yang belum, dan tombol Commit serta Auto Commit berada
di bawah daftar file.

### Compare Files

Di **Open a project** atau **Projects**, klik **Compare Files** di samping
**Open folder**. Pilih **Choose left file…** dan **Choose right file…**.
Gitok membandingkan kedua file langsung di perangkat, termasuk file di luar
repo atau dari dua repo berbeda. Tidak ada proyek yang dibuka atau ditambahkan
ke daftar terbaru.

Perbedaan disorot berdampingan. Gunakan **Previous Change** dan **Next Change**
untuk berpindah antarperubahan, **Swap** untuk menukar sisi, atau **Reload**
untuk membaca ulang file dari disk. Perbandingan ini hanya baca dan mendukung
file teks UTF-8 hingga 2 MiB dan 50.000 baris per file.

### Diff

![Diff README.md dengan tombol Discard this part dan Stage this part](docs/images/diff.png)

Diff tampil berdampingan dengan penanda tambah dan hapus. Bagian yang dipilih
bisa di-stage atau dibuang tanpa menyentuh perubahan lain di file yang sama.
Tekan **Space** pada file di daftar Changes untuk melihat diff. Gitok menyorot
kata yang berubah. Gunakan **Full Screen** untuk menyembunyikan panel lain
dalam mode **Unified** atau **Side by side**. Tekan **Esc** sekali untuk
memulihkan panel dan sekali lagi untuk menutup pratinjau.

Gunakan **Diff Theme** di toolbar **Changes**, perbandingan revisi atau
**Compare Files**. Pilihan awal **Follow app** mengikuti tema aplikasi.
Pilih **Light**, **Dark**, **Paper** atau **Midnight** untuk mengganti warna
area diff saja. Pilihan ini berlaku untuk semua tampilan diff teks dan
tersimpan saat Gitok ditutup. Posisi baca tetap sama saat tema berubah.

Untuk membuka kedua versi di aplikasi lain, pilih **Settings → External Diff Tool**.
Gitok mencari Meld (`meld`), KDiff3 (`kdiff3`), atau VS Code (`code --diff`) di PATH.
**Choose executable…** menerima program lain yang bisa membuka dua path file.
Pilih **External Diff** di **Full Screen**. Aplikasi menerima salinan lengkap
versi sebelum lalu sesudah, termasuk spasi yang disembunyikan di Gitok.
Misalnya, untuk perubahan yang belum di-stage, urutannya adalah versi di
staging lalu versi di working tree.

Setiap sisi dibatasi 16 MiB. Sisi yang belum ada atau sudah dihapus diwakili
file kosong. Mengedit salinan tidak mengubah proyek atau staging. Gitok
membersihkan salinan sementara ketika jendela Gitok ditutup.

Untuk memilih sebagian baris dalam satu bagian diff, buka **Lines…**.
Klik baris atau pakai **↑/↓** dan **Enter** atau **Space**. Untuk mengganti
teks, pilih baris lama (`-`) dan baris baru (`+`). **In commit** menandai
perubahan yang akan masuk commit, sedangkan **Unstaged** menandai perubahan
yang tertinggal. Periksa hasilnya lalu tekan **Stage selected** atau
**Unstage selected**. Keduanya hanya mengubah staging. Jika diff berubah,
buka ulang diff dan pilih lagi barisnya.

Seret pembatas **Side by side** untuk mengatur lebar kolom. **Word Wrap**
melipat baris panjang dan **Syntax** mewarnai kode. Dalam **Full Screen**,
pilih **Expand Context** untuk melihat 20 baris konteks atau **Show Full File**
untuk seluruh file dalam batas patch 4 MiB. **Ignore Whitespace** menyembunyikan
perubahan spasi. Ketiga opsi ini membuka pratinjau hanya baca. Pilih
**Restore original diff** sebelum stage atau discard.

Tekan **⌘F** di macOS atau **Ctrl+F** di Windows dan Linux untuk mencari
teks pada baris yang dimuat. Pencarian membedakan huruf besar dan kecil.
Gunakan Enter atau Shift+Enter untuk menelusuri hingga 1.000 hasil pertama.
Esc menutup pencarian. Di layar penuh, klik peta mini atau gunakan
**Previous Change** dan **Next Change** untuk berpindah antarperubahan.

Pilih **Mark as Reviewed** untuk menyimpan posisi baca file di komputer ini.
**Reviewed** berlaku untuk repo, file, dan acuan yang sedang dilihat.
**Changed since review** menandai edit berikutnya di working tree, termasuk
di Agent Worktree. **Review scope changed** berarti acuannya berbeda.
Di **Full Screen**, pilih **Open in Editor** untuk membuka baris teratas di
sisi hasil. Jika baris itu berpindah, Gitok hanya mengikutinya bila teksnya
ditemukan tepat satu kali di file lokal.

### Riwayat

![Tab History berisi daftar commit repo app](docs/images/history.png)

Tab **History** menampilkan hubungan antar-commit, branch, dan tag. Lingkaran
berlubang menandai merge. Pilih **All branches** untuk melihat juga branch
lokal dan remote yang belum digabung. Bila ada lebih dari sepuluh jalur,
gunakan panah di samping **File history…** untuk menggeser grafik.

Klik kanan commit yang memiliki label branch, tag, atau remote untuk memilih
**Solo** atau **Hide**. Solo menampilkan riwayat yang dapat dijangkau dari
label itu. Hide menampilkan riwayat dari label lain, termasuk leluhur yang
masih dipakai bersama. Pilih **Show All** untuk menghapus filter.

Pilih **Compare…** untuk membandingkan dua commit, branch, atau tag.
Saring hasil menurut bagian path, ekstensi, atau jenis perubahan. Gitok
membaca kedua revisi tanpa mengubah staging atau file lokal.

Pilih baris submodule untuk melihat arah perubahan dan hash yang dicatat
kedua revisi induk. Pilih **Compare submodule** untuk menelusuri file atau
submodule di dalamnya. Jika ada commit yang belum tersedia di repo aktif,
pilih **Fetch submodule**, tunggu hingga selesai, lalu pilih **Check again**.

Gunakan **Alt+Left** dan **Alt+Right** saat fokus di daftar, atau pilih
**Navigate back** dan **Navigate forward** di Command Palette untuk membuka
kembali repo, commit, atau diff tanpa berganti branch.

Untuk menelusuri satu file, buka **File history…** lalu cari nama atau path
file di commit terbaru. Anda juga bisa menekan **History** di panel diff
untuk memulai dari versi yang sedang ditinjau. Pilih revisi untuk membuka
diff. Gitok mengikuti perubahan nama yang dikenali Git.

**Blame** menampilkan penulis dan commit terakhir yang mengubah tiap baris
teks pada versi pilihan. Pilih baris untuk membuka detail commit. Tekan
**Esc** untuk kembali. Jika revisi itu menghapus file, Gitok menampilkan
isi sebelum penghapusan. Perubahan lokal yang belum masuk commit tidak ikut.

### Pengaturan

![Panel Settings dengan bagian General, Git, Appearance, dan Open repositories in](docs/images/settings.png)

Pengaturan mencakup autofetch, program Git, strategi pull, tema, ukuran font,
dan aplikasi terminal atau editor yang dibuka dari Gitok.

Gitok menyimpan `settings.json` dan satu cadangan `settings.json.bak` di
[folder pengaturan tiap kanal](docs/pengembangan.md#dev-dan-production).
Jika berkas utama rusak, Gitok memberi tahu Anda saat memakai cadangan.
Periksa kembali pilihan Anda, lalu simpan perubahan pengaturan untuk
memulihkan berkas utama. Jika kedua berkas rusak, tutup Gitok dan pindahkan
keduanya ke tempat aman sebelum memulai lagi dengan pengaturan bawaan.

Secara bawaan, Auto Commit memakai **No AI**. Saat Anda memilih Claude,
OpenCode, atau Hermes di **Settings → Agent**, Gitok memeriksa program
dengan `--help` tanpa mengirim isi repo. Saat Anda meminta pesan dengan AI,
Gitok mengirim nama file, cuplikan diff dan instruksi ke agent pilihan Anda.
[Aturan file sensitif](docs/instalasi.md#mengecualikan-file-dari-permintaan-ai)
dapat memblokir pengiriman file privat untuk Auto Commit, Code review dan
Agent task. Pilih **No AI** untuk menyusun pesan secara lokal.

Jika program hilang, draf tetap tersedia. Pilih **Agent settings** untuk
[memperbaiki lokasi program](docs/instalasi.md#agent-ai-opsional) atau
**Use a message without AI** untuk membuat satu pesan lokal.

Gitok menjalankan `git` yang sudah terpasang di komputer Anda. SSH, credential
helper, hook, dan tanda tangan commit berlaku sama seperti di terminal.

Untuk mencoba Gitok Dev, jalankan dari kode sumber. Jika Anda menggunakan
paket production, lihat [panduan update dan rollback](docs/instalasi.md#update-dan-rollback)
untuk memeriksa pilihan pembaruan pada platform Anda.

## Prasyarat aplikasi

- **Git CLI 2.38 atau lebih baru** membuka repo, mengelola perubahan dan
  berkomunikasi dengan remote, termasuk push ke fork. Pilih lokasi program di **Settings → Git**.
- **GitHub CLI** opsional untuk membaca Issues, PR dan Merge Queue dari
  dalam Gitok. Memilih remote atau membuka tautan di browser tidak
  memerlukan login melalui GitHub CLI.
- Lihat [panduan instalasi](docs/instalasi.md) bila Git atau GitHub CLI
  tidak ditemukan, atau PATH dari desktop berbeda dari terminal.

## Menjalankan dari kode sumber

Yang dibutuhkan:

- [Rust](https://rustup.rs) 1.100 atau lebih baru
- [Git](https://git-scm.com)
- peralatan build untuk OS Anda, lihat [panduan development](docs/pengembangan.md#persiapan)

```sh
git clone https://github.com/srctool/gitok
cd gitok
cargo run -p gitok-app -- /path/ke/proyek
```

Tanpa path, Gitok membuka proyek atau workspace terakhir sesuai pengaturan
**Settings → Start with**. Bila belum ada, pilih lewat **Open folder**.
Untuk berpindah proyek di jendela yang sama, klik nama proyek di kiri bawah atau
seret folder ke jendela. Selama jendela terbuka, Gitok mengingat repo yang dipilih
di tiap proyek dan draf pesan commit di tiap repo.

Di macOS, `./build-app.sh` membuat `Gitok Dev.app` yang bisa dibuka dari Finder.

Build lokal selalu bernama **Gitok Dev** dan terpisah dari Gitok yang terpasang.

## Meninjau kode sebelum commit

Pilih agent di **Settings**, lalu buka **Code review…** di bawah kotak pesan
commit pada tab **Changes**. Periksa cakupan sebelum menekan **Review**.
Jika ada perubahan yang di-stage, hanya bagian itu yang ditinjau. Jika tidak,
Gitok memakai perubahan file terlacak selain submodule.

Agent dan penyedianya bisa menerima path serta isi diff. Periksa dahulu agar
tidak mengirim rahasia. Gitok membatasi masukan ke 100 file dan 64 KiB diff,
serta menandai hasil parsial. Temuan menunjukkan file dan nomor baris pada
versi lama untuk penghapusan atau versi baru untuk penambahan. Tinjau saran
sendiri sebelum mengubah kode. Menutup dialog membatalkan permintaan aktif.

## Membagi perubahan menjadi beberapa commit

### Changelists

Di **Changes**, buka **Changelists…**. Ketik nama daftar lalu klik
**Create**. Pilih daftar tujuan dan klik **Add** atau **Move here** pada
file. Satu path hanya bisa masuk satu daftar. **Group unassigned** memakai
saran lokal yang sama dengan **Group staged…** untuk file yang masih bebas.

1. Tinjau file di bagian atas daftar. Klik **Diff** untuk membukanya di
   Changes. Buka kembali **Changelists…** untuk melanjutkan.
2. Jika ada file yang belum di-stage, pilih **Stage list** untuk menambahkan
   file tersebut. Untuk file bertanda **Partial**, Gitok mempertahankan
   pilihan staging Anda. Gunakan Changes untuk memilih baris lain.
3. Klik **Review commit…**, periksa daftar file dan pesan, lalu konfirmasi
   commit. Ulangi untuk daftar berikutnya. File di luar daftar tetap di
   staging jika sudah di-stage sebelumnya.

Gitok menyimpan nama daftar dan path di pengaturan lokal per repo dan
branch. File yang bersih tidak ditampilkan. Jika path tersebut berubah
lagi, file muncul kembali di daftar yang sama. **Remove** melepaskan file
dari daftar. **Delete list** menghapus daftar tanpa mengubah file atau index.

### Group staged

Stage file atau bagian file yang akan diproses. Di tab **Changes**, buka
**Group staged…**. Gitok mengusulkan kelompok berdasarkan folder, dokumentasi,
tes, dan kode lain. Pengelompokan berlangsung di komputer Anda tanpa agent.

Gunakan **Split** untuk membuat kelompok baru dari satu file, atau tombol panah
untuk memindahkannya ke kelompok sebelah. **Skip** membiarkan file tetap di
staging. Anda bisa mengedit pesan tiap kelompok, membatalkan seluruh rencana
dengan **Cancel**, atau menekan **Commit** untuk menjalankan kelompok yang
berisi file secara berurutan.

Gitok hanya memakai isi yang di-stage. Jika berhenti di tengah, periksa hash
commit yang sudah dibuat dan daftar file yang belum terkonfirmasi. Periksa
juga **History** bila hook Git mengubah hasil commit. Buka **Group staged…**
lagi untuk meninjau sisa perubahan.

Di **Settings → Commit message preferences…**, pilih bahasa Inggris atau
Indonesia dan format biasa atau Conventional Commits. Pilihan ini berlaku
untuk saran lokal dan permintaan pesan ke agent. Instruksi tambahan hanya
dikirim untuk **Auto Commit** dengan AI. Lokasi program disimpan per agent
dan juga dipakai untuk **Code review**. Kosongkan isian untuk memakai PATH.

## Mengubah riwayat dan menyelesaikan konflik

Mulai dengan working tree dan staging yang bersih. Di **History**, pilih
commit lalu buka **Edit history…**. Periksa branch tujuan dan commit sebelum
menyetujui **Cherry-pick** atau **Revert**. Keduanya membuat commit baru.
Untuk mengambil commit dari branch lain, aktifkan **All branches**.

**Interactive rebase** mencakup commit yang dipilih hingga HEAD. Atur
urutan dari atas ke bawah atau gunakan **Drop** untuk mengeluarkan commit.
Sisakan setidaknya satu commit. Gitok mendukung rentang tanpa merge dari
100 commit terakhir di jalur induk pertama. Jalankan Fetch sebelum meninjau
peringatan publikasi karena pemeriksaan memakai referensi remote lokal.
Koordinasikan dengan tim sebelum menulis ulang riwayat bersama.

Di **Branches**, klik **Merge** atau pilih **Merge into current branch** dari
menu klik kanan. Pratinjau menunjukkan commit sumber dan tujuan, jumlah
commit yang berbeda, file yang akan berubah, serta kemungkinan konflik.
Gitok membandingkan commit tanpa mengubah working tree atau staging.
Untuk riwayat yang bercabang, Git perlu mendukung `merge-tree --write-tree`.
Perubahan lokal dan pengaturan Git masih bisa memengaruhi hasil merge.

Pilih **Refresh** untuk menghitung ulang. Saat Anda menyetujui merge, Gitok
memeriksa kedua branch lagi. Jika salah satunya berubah, tinjau hasil baru
sebelum menyetujui ulang. Jika branch berubah saat menunggu antrean, Gitok
menghentikan operasi. Buka kembali **Merge** untuk melihat pratinjau terbaru.

Jika Git berhenti karena konflik, pilih **Resolve…** di pesan untuk membuka
file pertama di repo asal. Untuk file lain, pilih file di **Changes**.
Periksa kedua versi, sunting hasilnya dan tinjau diff sebelum
menandai file selesai. Saat rebase, sisi ours mengikuti riwayat yang sedang
dibangun dan theirs berasal dari commit yang sedang diterapkan. Untuk file
biner, tautan, teks non-UTF-8 atau file di atas 512 KiB, gunakan editor luar.

Setelah semua konflik selesai, periksa staging dan pilih **Continue** untuk
cherry-pick, revert atau rebase. **Abort** dapat membuang hasil penyelesaian
konflik. Simpan salinan perubahan penting dan pindahkan file yang belum
dilacak ke tempat aman sebelum membatalkan. Untuk merge biasa, buat commit.

## Menugaskan perubahan di worktree terpisah

1. Pilih agent di **Settings**. Buka **Worktrees**, masukkan nama branch
   baru, lalu pilih **Create worktree**. Gunakan nama yang belum dipakai
   agar branch dimulai dari commit saat ini.
2. Di baris worktree baru, pilih **Agent task…**. Periksa branch, commit,
   folder, dan nama agent. Masukkan path relatif satu file yang sudah
   dilacak Git beserta instruksi. Worktree harus bersih.
3. Pilih **Send file and run** hanya jika instruksi, path dan seluruh isi
   file boleh dikirim ke agent dan penyedianya. Batasnya 64 KiB untuk teks
   UTF-8 dan 4 KiB untuk instruksi. **Stop** membatalkan proses. Menutup
   dialog saat proses berjalan juga membatalkannya.
4. Pilih **Review changes** untuk membuka worktree. Periksa diff di
   **Changes**. Stage bagian yang diinginkan dan buat commit. Jika dialog
   sudah tertutup, gunakan **Open** pada baris worktree.
5. Buka kembali repo tujuan dan pilih branch tujuan. Di **Branches**,
   gabungkan branch tugas. Hapus worktree hanya setelah pekerjaan tersimpan.
   Cadangkan sendiri file yang diabaikan Git sebelum menghapus folder.

## Workspace Sessions

Buka **Projects → Sessions…** atau cari **Workspace Sessions** di Command
Palette. Beri nama sesi, misalnya *Kantor*, lalu pilih **Save session**.
Pilih **Open** untuk kembali ke proyek atau workspace tersebut, beserta
urutan tab repo, panel, filter History, posisi review dan draf commit.
Gunakan **Update** untuk menyimpan ulang sesi atau **Delete** untuk
menghapusnya. Keduanya meminta konfirmasi.

Gitok membaca ulang status repo dan tidak menjalankan checkout. Jika branch
berubah, Gitok menampilkan nama branch terbaru dan melepas filter lama.
Commit yang masih tersedia dapat dibuka kembali berdasarkan hash. Diff
yang sudah hilang dilewati. Operasi Git yang sedang berjalan saat sesi disimpan
tidak dijalankan ulang.

Draf disimpan sebagai teks biasa dalam `sessions.json` di folder pengaturan
lokal. Hindari menyimpan rahasia dalam pesan commit. Bila draf saat ini berbeda,
pilih **Open, keep drafts** untuk mempertahankannya atau **Open, replace drafts**
untuk memakai draf yang tersimpan. Sesi hanya diperbarui saat Anda menyimpannya.

### Jika Gitok berhenti saat operasi berjalan

Selama operasi antrean Gitok berjalan di proyek terbuka, Gitok menyimpan
salinan pemulihan sementara di folder pengaturan lokal, dalam
`recovery/run-*/pending.json`. Salinan ini memuat draf commit dalam teks
biasa, lokasi repo, konteks tampilan, identitas HEAD dan nama operasi.
Hindari menulis rahasia dalam draf. Salinan dibersihkan saat operasi selesai.

Jika aplikasi berhenti mendadak, buka kembali proyek atau workspace yang
sama. Bila pengaturan membuka proyek terakhir aktif, Gitok melakukannya
saat mulai. Setelah membaca status Git terbaru, Gitok memulihkan tab dan
draf yang masih sesuai tanpa mengganti draf yang sudah terisi. Gitok
memberi tahu operasi yang terputus serta perubahan branch atau HEAD.
Salinan pemulihan digunakan sekali. Sesi bernama tetap terpisah.

Perintah Git yang sudah dimulai bisa selesai setelah aplikasi berhenti.
Periksa **Changes**, **History** dan tujuan push sebelum mencoba lagi.
Gitok tidak mengulangi operasi atau berpindah branch saat memulihkan sesi.
Untuk menyimpan draf saat tidak ada operasi berjalan, gunakan sesi bernama.

## Workspace untuk beberapa repo

1. Buka **Projects → New workspace…** dan beri nama workspace.
2. Klik **Add repositories…** untuk memilih folder repo. Gitok juga mengenali
   subfolder di dalam repo. Untuk mencari beberapa repo sekaligus, klik
   **Scan folder…** lalu centang hasil yang ingin disertakan.
3. Pilih **Save and open**. Untuk mengubah nama atau anggota, pilih **Edit…**
   pada baris workspace di **Projects**. Melepas centang tetap menyimpan
   folder dan seluruh riwayat Git di disk.

Pemindaian berhenti di setiap repo yang ditemukan dan melewati symlink anak.
Gunakan **Add repositories…** untuk repo independen di dalam repo lain.
Submodule terbuka bersama induknya dan hanya muncul sekali. Repo yang hilang
ditandai tanpa menutup repo lain.

Angka di sidebar menunjukkan jumlah path yang berubah, termasuk file yang
sebagian sudah di-stage. Setiap path dihitung sekali. **↓** menunjukkan commit
yang perlu di-pull dan **↑** commit yang perlu di-push berdasarkan data lokal
terakhir. Arahkan penunjuk ke baris untuk melihat branch, path, dan rincian.

Klik kanan repo untuk memilih **Add Repository**, **New Group** atau
**Pin to Favorites**. Masukkan nama grup yang sudah ada untuk bergabung.
Seret grup atau repo untuk mengubah urutan. Submodule mengikuti induknya.
Gunakan ikon kaca pembesar untuk mencari nama dan menyaring status.
Pencarian juga menjangkau grup yang dilipat. Ikon peringatan dengan teks
**conflicts** menunjukkan jumlah file yang belum diselesaikan. Klik kanan
repo dan pilih **Repository Label** untuk memberi warna dan ikon.

Untuk memantau satu folder, klik kanan repo di grup tujuan dan pilih
**Watch Folder**. Gitok memeriksanya setiap 30 detik selama proyek aktif.
Klik **Review** saat ada temuan baru, lalu centang repo yang ingin ditambah.
Pemindaian berhenti di akar repo agar submodule tetap mengikuti induknya.
Klik **Stop** untuk berhenti lebih awal.

Buka **Repository Dashboard** lewat ikon di atas sidebar atau Command Palette.
Dasbor menghitung semua repo yang terbuka sekali per path. Klik nama untuk
membuka repo. Gunakan tombol pilihan di sebelah kiri untuk memilih beberapa
repo dan meninjau target Fetch atau Push yang memenuhi syarat.

### Tab repo dan jendela baru

Klik kanan repo lain di sidebar dan pilih **Open in New Tab**. Klik nama
tab untuk kembali ke repo sebelumnya. Gitok mengingat draf commit, file
yang dipilih di Changes, dan posisi baca diff. Jika dua repo bernama sama,
tab juga menampilkan folder pembeda. Arahkan penunjuk ke tab untuk melihat
path lengkap.

Tombol **×** menutup tab. Repo tetap ada di sidebar, tempat Anda bisa
memantau operasi Git yang sedang berjalan. Saat tersisa satu repo di baris
tab, baris itu otomatis disembunyikan.

Untuk bekerja di jendela terpisah, klik kanan repo dan pilih **Open in
New Window**. Untuk worktree lain, pilih **New Window** di **Worktrees**.
Setiap jendela menjalankan proses Gitok sendiri dengan antrean terpisah.

### All Changes

Jika ada lebih dari satu repo terbuka, pilih **All Changes** di sebelah
tab repo atau melalui Command Palette. Pilih **Project**, **Repository**
atau **Change type** untuk mengelompokkan daftar. Pilih grup sidebar
untuk membatasi cakupan, lalu **All projects** untuk melihat semuanya lagi.
Submodule mengikuti grup induknya.

Klik file atau tekan **↑/↓** untuk meninjau diff. Periksa repo, path dan
branch yang tampil di atas diff. File yang baru sebagian di-stage memiliki
baris **Staged** dan **Unstaged**. Gunakan **Stage** atau **Unstage**
di baris terkait untuk seluruh file, atau **Lines…** untuk beberapa baris.

Memilih file juga memilih repo untuk commit. Periksa tujuan di atas draf.
**Commit** hanya merekam isi staging repo aktif. Draf repo lain tetap
tersimpan. Jika branch, HEAD atau staging berubah sebelum commit dijalankan,
perbarui daftar dan tinjau ulang. Klik **Changes** untuk kembali ke satu repo.

### Fetch dan Push

Klik **↓** di sebelah **Pull** untuk meninjau commit dari upstream yang
belum ada di branch lokal. Klik **↑** di sebelah **Push** untuk meninjau
commit lokal yang belum ada di tujuan Push. Di **History**, pilih commit
lalu file untuk membaca diff. **Show All** menghapus filter.

Pratinjau hanya membaca riwayat lokal. Periksa nama branch pembanding dan
waktu Fetch di atas daftar. Gitok memakai catatan Fetch pada workspace
aktif atau entri `FETCH_HEAD` yang cocok dengan branch, alamat, dan commit.
Jika tertulis **Last fetch unknown**, jalankan Fetch untuk remote yang
sesuai. Untuk fork yang berbeda dari sumber Pull, gunakan
`git fetch <nama-remote-fork>`. Jika muncul **↑?**, klik untuk melihat
informasi yang masih dibutuhkan atau pilih tujuan melalui **Remotes**.

Gunakan **Fetch** untuk memperbarui data remote. Di **Fetch all** atau
**Push all**, periksa daftar repo, pilih grup, Favorites, atau repo satu per
satu, lalu konfirmasi. Setiap repo diproses sekali meski juga disematkan.
Push mendahulukan submodule. Periksa hasil tiap repo sebelum menutup dialog.
Jika konfigurasi remote atau Push berubah saat menunggu giliran, Gitok
menghentikan Push tersebut. Baca ulang status dan tinjau tujuannya.

## Identitas Git

Periksa nama dan email Git di atas draf commit atau di **Remotes**.
Jika author dan committer berbeda, Gitok menampilkan keduanya.
**Expect this identity** menyimpan acuan di pengaturan lokal Gitok untuk
workspace bernama atau proyek yang sedang dibuka. Gunakan **Clear
expectation** untuk menghapus acuan. Pilihan ini tidak mengedit konfigurasi
Git. Jika Anda mengganti nama workspace, periksa kembali acuannya.

Peringatan **Identity mismatch** menunjukkan perbedaan dengan acuan.
Periksa juga baris repo di pratinjau Push All, Fetch All dan Smart
Submodule Sync. Jika identitas berubah saat commit menunggu giliran,
Gitok menghentikan commit. Muat ulang lalu periksa identitas dan staging.

## Push ke fork atau branch lain

Panah ↓ mengikuti sumber Pull. Panah ↑ mengikuti tujuan Push yang
ditampilkan di tombol. Hitungan memakai ref lokal terakhir. **↑?** berarti
belum ada hitungan yang dapat dipercaya, misalnya saat alamat Push berbeda
dari Fetch. Jika fork sudah memuat semua commit lokal, Gitok menonaktifkan
Push meski branch lokal lebih maju dari repo tim.

1. Buka **Remotes**, cari remote tujuan, lalu klik **Push to…**.
2. Periksa alamat dan masukkan nama branch tujuan. Pilih **Review push**.
   Jika jumlah commit keluar belum tersedia, gunakan **Check remote branch**
   untuk memeriksa branch di server tanpa menerbitkannya.
3. Pilih **Push once** untuk mengirim commit yang ditinjau satu kali.
   **Remember for this branch** hanya menyimpan tujuan Gitok di konfigurasi
   lokal repo. Pilihan ini tidak mengirim commit atau mengubah upstream
   Pull dan tujuan Push di terminal. Gunakan **Restore Git default** untuk
   menghapus pilihan.

**Publish & track** menetapkan upstream Pull untuk branch baru setelah
pengiriman berhasil. **Push once** dapat dipakai untuk menerbitkan branch
tanpa mengatur upstream. Bila satu remote mengirim ke beberapa alamat,
buat remote terpisah untuk satu alamat dahulu. Gitok juga menahan Push
cepat untuk refspec ganda, mode matching dan mirror. Pilih **Review push
target** untuk membuka **Remotes**. Saat tujuan ambigu, Sync berhenti
sebelum Pull. Anda tetap bisa menjalankan Pull secara terpisah.

Jika Push gagal dan tujuan memiliki ref pelacakan, pilih **Compare last fetch**
langsung di pesan. Gitok memeriksa kembali konfigurasi tujuan lalu membandingkan
ref lokal dengan commit yang hendak dikirim. Periksa waktu Fetch terakhir
sebelum mengambil keputusan. **Show details → Choose another remote** membuka
daftar remote untuk memilih **Push to…** atau menambah remote.
Untuk repo GitHub, **Create fork on GitHub…** membuka halaman pembuatan fork.
Gitok tidak membuat fork atau memindahkan tujuan secara otomatis.

Sesudah Push terkonfirmasi, **Open pull request…** tersedia bila Gitok
dapat menentukan pasangan branch GitHub yang berbeda di repo yang sama
atau fork bernama sama. Tinjau sumber dan tujuan sebelum membuka browser.
Periksa hasil perbandingan dan kirim PR di GitHub. Memilih sumber Issues
di tab Remotes tidak mengubah tujuan Push.

## Browse files

Di **History**, pilih commit lalu klik **Browse files…**. Buka folder dan file
untuk melihat versi pada commit itu. **Diff with working tree** menampilkan
perubahan yang dilacak Git pada path yang sama, termasuk perubahan yang belum
di-stage. **Show file** kembali ke isi commit. Tidak ada checkout atau perubahan
staging. Pratinjau dibatasi pada teks UTF-8 hingga 512 KiB. Submodule ditampilkan
sebagai penunjuk commit.

## Daily Summary

Buka **Daily Summary** dari Command Palette, pilih repo, lalu klik **Create local draft**.
Bagian *Committed today* memuat judul commit sejak tengah malam waktu lokal
dalam riwayat HEAD tiap repo, sesuai email author Git yang aktif di repo itu.
Bagian *Local changes* merangkum jumlah file yang berubah tanpa menyertakan
nama file, isi file, atau diff. File yang baru sebagian di-stage dihitung sekali
dalam total dan muncul di kedua kategori.

Edit draf lalu klik **Copy Markdown** untuk menyalinnya. Jika sudah memilih
agent di Settings, hapus dulu nama repo, branch, atau judul commit yang sensitif
sebelum menekan **Send to**. Agent menerima teks hasil edit dan dapat memakai
layanan jaringan. Hasilnya menggantikan draf dan masih bisa diedit.

## Smart Workspace Sync

Jalankan **Fetch** untuk memperbarui acuan lokal. Buka **Smart Workspace
Sync** di Command Palette atau ikon folder sinkronisasi di sidebar workspace.
Pilih repo dan submodule satu per satu, termasuk induk yang perlu mencatat
pointer baru. Pilih **Include staged** hanya untuk repo yang seluruh isi
staging-nya ingin Anda commit. Klik **Preview plan**.

Gitok meminta persetujuan per tahap. Pull hanya melakukan fast-forward ke
commit yang ditinjau. Jika branch bercabang atau masih ada file di staging
pada repo yang perlu Pull, selesaikan Pull secara terpisah. Periksa pesan
dan file sebelum menyetujui commit. Klik **Review next phase** untuk membaca
ulang kondisi Git sebelum memperbarui pointer dan mengirim commit dari
submodule terdalam ke induk.

Setelah kegagalan, perbaiki masalah lalu klik **Review remaining steps**.
Jika hasil Push belum jelas, lakukan Fetch di tujuan terlebih dahulu.

## Smart Submodule Sync

Untuk memperbarui pointer sekaligus mengirim commit, pilih repo induk atau
salah satu submodule-nya. Buka **Smart Submodule Sync** lewat Command Palette
atau ikon folder sinkronisasi pada proyek tunggal. Repo independen lain
di workspace tidak ikut.

1. Commit perubahan file di tiap repo lebih dulu. Gitok hanya membuat commit
   untuk pointer submodule. File lain yang sudah di-stage tetap di staging.
   Jika pointer sudah di-stage, commit atau unstage pointer itu dulu.
2. Periksa urutan, branch, tujuan push, dan hash yang akan dicatat. Contohnya,
   jika `app` memakai `libs` dan `libs` memakai `ui`, Gitok mengirim commit
   `ui` dahulu, mencatat dan mengirim perubahan di `libs`, lalu memperbarui
   `app`. Submodule yang belum diinisialisasi dilewati. Jika kedua commit
   sudah ada, pilih **Compare** di langkah pembaruan pointer untuk meninjau
   file. Tindakan ini menutup pratinjau tanpa menjalankan sync. Buka kembali
   **Smart Submodule Sync** untuk meninjau rencana terbaru sebelum mengirim.
3. Pilih **Commit pointers and push**, atau **Push commits** bila semua
   pointer sudah sesuai. Gitok tidak melakukan pull dalam proses ini.

Jika ada langkah yang gagal atau target berubah, Gitok berhenti dan menampilkan
hasil tiap langkah. Commit dan push yang berhasil tetap berlaku. Setelah
masalahnya beres, pilih **Review remaining steps** untuk membaca ulang repo.
Periksa dan setujui rencana baru sebelum melanjutkan. Jika push terputus dan
hasilnya belum jelas, tutup dialog, jalankan **Fetch**, lalu buka kembali
**Smart Submodule Sync**.

## Clone dan repo baru

Di **Projects** (atau daftar proyek saat belum ada proyek), pilih **Clone**
untuk mengambil repo dari URL HTTPS atau SSH, atau **Initialize** untuk
menjadikan folder yang sudah ada sebagai repo Git. Untuk Clone, pilih folder
induk lewat **Choose folder…**. Isi nama subfolder, atau tekan **Use repo
name** untuk memakai nama dari URL. Path lengkap tujuan tampil sebelum Clone
dimulai.

Clone hanya berjalan ke folder kosong atau folder baru. Folder yang sudah berisi
file tidak diubah; pilih folder atau nama lain. Clone yang berjalan bisa
dibatalkan. **Initialize** tidak men-stage atau commit file yang sudah ada.
Setelah selesai, repo dibuka dan masuk daftar **Projects**.

## Issues dan pull request GitHub

Panel ini memakai [GitHub CLI](https://cli.github.com/) untuk membaca GitHub.com.
Gunakan akun yang sudah masuk di `gh`. Untuk masuk, jalankan
`gh auth login --hostname github.com --web`. Pastikan akun memiliki akses baca
ke repo, Issues, pull request dan status pemeriksaan yang ingin dilihat.
Gitok tidak menyimpan token. Operasi Git lokal tetap bisa dipakai tanpa `gh`.

1. Di **Remotes**, pilih **Use for Issues & PRs** pada remote GitHub.
   Pilih **upstream** jika **origin** menunjuk ke fork pribadi dan Anda
   ingin mengikuti repo utama. Pilihan ini tidak mengubah tujuan push.
2. Klik **GitHub · Issues & PRs** atau klik kanan repo di sidebar lalu pilih
   **Issues** atau **Pull Requests**. Periksa nama `owner/repo` di judul
   dan akun di bagian bawah. **Refresh** memuat ulang halaman pertama.
3. Gunakan **Load more** untuk membaca 25 entri berikutnya. Pencarian
   judul atau nomor dan filter pribadi berlaku pada entri yang sudah dimuat.
   **Details** menampilkan deskripsi dan komentar percakapan. **Diff**
   membaca perubahan PR tanpa checkout. Pilih **Open on GitHub** untuk
   menanggapi, memberi review, atau melakukan merge di browser.
4. Di **Merge Queue**, biarkan nama branch kosong untuk branch bawaan
   atau masukkan nama branch tujuan lalu pilih **Show branch**. Antrean
   kosong berbeda dari antrean yang tidak tersedia. Posisi berasal dari
   GitHub. Persetujuan review saja tidak memasukkan PR ke antrean.

Jika berganti akun di GitHub CLI, tekan **Refresh**. Gitok membuang data
lama ketika respons berikutnya menunjukkan akun berbeda. Saat offline
atau batas API tercapai, daftar dapat dicoba kembali lewat **Refresh**.

## Remote dan strategi pull

Buka **Remotes** di repo yang dipilih. Isi nama dan URL, lalu pilih **Add
remote**. Untuk mengganti alamat, pilih **Edit**, periksa alamat lama dan
baru, lalu konfirmasi. Alamat push yang dikonfigurasi terpisah tetap berlaku.
Ikon tempat sampah meminta konfirmasi sebelum menghapus remote beserta
referensi pelacakan dan kaitan upstream. Branch lokal, file, dan repo di
server tetap ada.

Di **Settings → Git**, pilih executable Git yang Anda percayai. Gitok
menjalankan `--version` sebelum menyimpan pilihan. **Use PATH** mengembalikan
pencarian Git ke PATH.

Pilihan **When pulling** berlaku untuk **Pull** dan **Sync** di semua repo.
**Follow git** mengikuti konfigurasi Git dan memakai merge jika belum ada
strategi. **Merge** melakukan fast-forward bila memungkinkan. **Rebase**
menempatkan ulang commit lokal di atas commit remote. **Fast-forward only**
berhenti jika kedua sisi sudah punya commit masing-masing.

Jika **Switch**, **Pull** atau **Sync** mendeteksi file lokal yang akan
tertimpa, pilih **Review changes** untuk memeriksa file di repo asal.
Gitok membuka diff yang masih tersedia di Changes. File yang diabaikan
Git mungkin perlu diperiksa di editor luar. Simpan perubahan dengan commit
atau stash bila perlu, lalu ulangi tindakan sendiri.

Pull dapat memperbarui informasi remote melalui Fetch sebelum berhenti.
Gitok menonaktifkan autostash untuk Pull dan Sync tanpa mengubah konfigurasi
Git Anda. Rebase dapat meminta Anda membersihkan perubahan lokal lebih dulu.

## Navigasi keyboard

Gunakan Tab untuk memindahkan fokus ke sidebar. Pilih repo dengan ↑ atau ↓,
lalu tekan Tab sampai file yang ingin ditinjau mendapat fokus. Tekan Enter
untuk membuka diff. Dari baris file, tekan Shift+F10 dan pilih **Stage**.
Gunakan Tab untuk masuk ke kotak pesan, ketik pesan commit dan tekan **⌘Enter**
di macOS atau **Ctrl+Enter** di Windows dan Linux.

## Command Palette

Tekan **⌘K** di macOS atau **Ctrl+K** di Windows dan Linux, atau klik kaca
pembesar di kiri bawah. Ketik nama tindakan, pilih dengan ↑ atau ↓, lalu tekan
Enter. Alasan tindakan yang belum tersedia tertulis di sebelah namanya.

- **Find files** mencari nama atau path di repo terpilih. Pilih perubahan untuk
  membuka diff. Bila satu file punya perubahan di **Staged** dan **Changes**,
  pilih versi yang ingin dibaca. File bersih ditunjukkan di pengelola file.
- **Find commits** mencari teks dalam pesan commit atau awalan hash sepanjang
  minimal empat karakter di riwayat HEAD. Tekan Enter untuk membuka isi commit.

Palet menampilkan hingga 60 hasil. Persempit pencarian bila perlu. Esc pertama
mengosongkan pencarian yang terisi. Saat kotaknya kosong, Esc menutup palet.

## Riwayat operasi dan pemulihan

Pilih **Minimize** untuk menyembunyikan pesan operasi dan melanjutkan
pekerjaan. Selama proyek terbuka, pilih ikon tanda seru di samping repo
untuk membaca kembali pesannya. Pilih lagi untuk melihat kegagalan lain
di repo yang sama. Dengan keyboard, arahkan fokus ke ikon lewat **Tab**
lalu tekan **Enter**. Auto Fetch menggabungkan laporan berulang per repo.

Jika Git masih mengunci index, Anda tetap bisa membaca diff, menyunting
draf, dan bekerja di repo lain. Tunggu Git selesai, lalu pilih **Check
again** di Changes. Gitok tidak menghapus `index.lock`. Arahkan penunjuk
ke tombol tersebut untuk melihat lokasi lock yang sudah disamarkan.

Saat Commit, Push, Push All atau Fetch All gagal, pilih **Show details** untuk
melihat langkah dan keluaran Git. **Copy details** menyalin teks tersebut.
Gitok menyamarkan pola kredensial umum, direktori pengguna dan pengenal
folder sementara macOS.
Periksa lagi sebelum membagikannya karena hook dapat menulis teks apa pun.
**Check again** membaca ulang repo lokal tanpa mengulang operasi. Jika
koneksi putus saat Push, pilih **Check remote**. Untuk Push All, kembali
ke proyek asal untuk memeriksa repo yang gagal. Gitok mencari commit
di branch tujuan yang ditinjau tanpa mengirim ulang atau melanjutkan
antrean. Jika server belum menjawab atau riwayat lokal belum cukup untuk
membuktikan hasilnya,
status tetap **Push status unknown**. Periksa riwayat tujuan sebelum
memutuskan untuk mengirim lagi.

Buka **History → Activity** atau cari **Activity and Recovery** di Command
Palette. **This window** menampilkan operasi repo aktif dari 200 tindakan
terakhir di jendela tersebut. Gitok menyimpannya di memori hingga 24 jam
atau sampai jendela ditutup, mana yang lebih dulu.

Jika ada operasi, pilih **Preview diagnostics** untuk meninjau laporan
repo aktif. JSON hanya berisi waktu UTC, jenis operasi, durasi dalam
milidetik, dan hasil. Nama branch, lokasi repo, isi commit, keluaran Git,
dan reflog tidak disertakan. **Copy JSON** menyalin pratinjau ke clipboard.
**Save JSON…** menyimpan isi yang sama ke berkas baru tanpa menimpa berkas
lama. Gitok tidak mengirim laporan ke server. Salinan dan berkas yang
Anda buat tetap berada di luar batas penyimpanan Activity.

**Local reflog** membaca hingga 150 perpindahan ref yang masih dicatat Git.

1. Cari commit sebelum reset atau amend. Untuk branch yang dihapus lewat
   Gitok, cari juga entri penghapusan di **This window**.
2. Klik **View** untuk memeriksa commit dan diff file. Pilih **Recover**,
   isi nama branch baru, lalu pilih **Create branch**. Gitok tidak berpindah
   branch dan tidak mengubah staging atau file kerja.
3. Untuk commit lokal terakhir yang memenuhi syarat, **Review undo** membuka
   pratinjau. Periksa isinya sebelum menyetujui. Gitok tidak membalik push.

Reflog bisa kedaluwarsa dan objek commit bisa sudah dibuang Git.
Perubahan yang belum pernah tersimpan di Git belum tentu dapat dipulihkan.

## Tampilan dan diff

Di **Settings → Appearance**, pilih tema sistem, terang, gelap, **Paper**
(terang hangat), atau **Midnight** (gelap kebiruan) dan atur ukuran teks.
Seret pembatas sidebar atau daftar file untuk mengatur lebarnya.
Gitok menyimpan pilihan itu untuk sesi berikutnya. Selama proyek terbuka,
setiap repo mengingat tab, lebar panel dan posisi gulir daftarnya. Saat
kembali ke Changes, Gitok membuka ulang diff bila file masih tercantum di
kelompok yang sama setelah refresh.

Di **Changes**, seret file biasa ke **Drop to stage** atau **Drop to unstage**
di bawah daftar. Tekan Esc untuk membatalkan. Tombol dan pintasan tetap tersedia.

Klik kanan pada repo, branch, commit, atau file untuk membuka menu tindakan.
Untuk satu bagian diff, gunakan baris tombol di bawah bagian tersebut.
Dengan keyboard, pindahkan fokus ke baris atau tombol lalu tekan **Shift+F10**.
Pilih tindakan dengan tombol panah dan Enter. Tekan Esc untuk menutup menu.

Di atas diff teks, klik **Side by side** untuk membandingkan dua kolom atau
**Unified** untuk kembali ke satu kolom. Pilihan ini berlaku juga untuk file
berikutnya. Tombol stage, unstage, dan discard per bagian tetap tersedia sesuai
jenis perubahan.

Untuk PNG, JPEG, GIF, dan WebP, **Before** dan **After** menampilkan gambar
serta dimensinya. Di **Changes**, Gitok membandingkan versi di staging dengan
file di folder kerja. Di **Staged**, pembandingnya adalah commit terakhir.
Di riwayat, Gitok membandingkan commit dengan induk pertamanya. Pratinjau
memakai bingkai pertama untuk animasi dan dibatasi hingga 16 MiB per file
dan 4096 piksel per sisi.

## Membuka versi lama

Di **History**, buka commit lalu klik hash pendek untuk menyalin hash lengkap.
Untuk menyalin nama branch, klik ikon salin di sebelah namanya di **Branches**.

Pilih **Check out…** di detail commit untuk membuka versi itu di folder kerja.
Git mempertahankan perubahan lokal yang bisa dibawa dan menolak checkout jika
perubahan itu akan tertimpa. Posisi branch tetap sama.

Dalam keadaan **detached HEAD**, commit baru tidak masuk ke branch mana pun.
Di **Branches**, gunakan **Create branch** untuk menyimpan pekerjaan di posisi
ini. Jika hanya ingin melihat-lihat, pilih **Switch** pada branch semula untuk
kembali.

## Mengubah atau membatalkan commit terakhir

Buka commit paling baru di **History**, atau cari **Amend last commit** atau
**Undo last commit** di Command Palette. Periksa hash, branch, dan daftar file
di dialog sebelum menyetujui.

- **Amend** mengganti commit terakhir. Untuk memperbaiki pesan saja, kosongkan
  **Staged** terlebih dahulu. Untuk mengganti isinya, stage perubahan yang
  diinginkan di **Changes**. Dialog menampilkan pesan lama, perubahan tambahan
  di staging, dan isi akhir commit dibandingkan dengan induk pertamanya.
- **Undo last commit** memindahkan HEAD ke induk pertama. Isi staging dan file
  kerja tetap utuh. Perubahan commit yang dibatalkan bergabung dengan staging
  yang ada, sehingga perubahan yang saling membatalkan bisa hilang dari daftar.
  Edit yang belum di-stage tetap di luar staging. Gitok mengisi draf yang kosong
  dengan pesan lama. Hash sebelum Undo tersimpan di `ORIG_HEAD` sampai operasi
  Git lain menimpanya.

Undo pada commit pertama mengembalikan branch ke keadaan tanpa commit.
Untuk merge, membuat commit biasa setelah Undo tidak mengembalikan hubungan
dengan induk kedua.

Kedua tindakan hanya mengubah riwayat lokal. Gitok memperingatkan jika commit
sudah ada di branch remote yang diketahui secara lokal. Jalankan **Fetch** dahulu
jika informasi itu mungkin tertinggal. Koordinasikan perubahan riwayat yang
sudah dibagikan dengan tim.

## Status platform

| Platform | Kompilasi | Tes | Aplikasi |
| --- | --- | --- | --- |
| macOS Apple Silicon | Lulus | Lulus | Dipakai dan diuji |
| macOS Intel | Lulus | Belum dijalankan | Belum diuji |
| Windows x64 | Lulus | Lulus | Jendela terbuka di CI, belum dipakai sehari-hari |
| Linux x64 | Lulus | Lulus | Jendela terbuka di CI (X11 dan Wayland). Paket rilis: `.tar.gz`, AppImage, `.deb`, `.rpm`, dan Flatpak |

## Dokumentasi

- [Panduan development](docs/pengembangan.md): persiapan, tes, dan masalah umum
- [Arsitektur](docs/arsitektur.md): pemilik keadaan, aturan antrean, dan cara menambah operasi
- [Keputusan arsitektur](docs/keputusan.md): pilihan utama beserta alasannya
- [Prosedur rilis](docs/rilis.md): versi, paket, dan publikasi
- [Perubahan](CHANGELOG.md)
- [Roadmap](NEXT.md): yang sedang dan akan dikerjakan

## Lisensi

[Apache-2.0](LICENSE)
