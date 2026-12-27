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

### Diff

![Diff README.md dengan tombol Discard this part dan Stage this part](docs/images/diff.png)

Diff tampil berdampingan dengan penanda tambah dan hapus. Bagian yang dipilih
bisa di-stage atau dibuang tanpa menyentuh perubahan lain di file yang sama.

### Riwayat

![Tab History berisi daftar commit repo app](docs/images/history.png)

Tab **History** menampilkan hubungan antar-commit, branch, dan tag. Lingkaran
berlubang menandai merge. Pilih **All branches** untuk melihat juga branch
lokal dan remote yang belum digabung. Bila ada lebih dari sepuluh jalur,
gunakan panah di samping **File history…** untuk menggeser grafik.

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

Bawaannya, Auto Commit tidak memakai AI dan tidak mengirim apa pun. Bila Anda memilih
agent di **Settings**, nama dan diff file yang dijelaskan dikirim ke agent itu.

Gitok menjalankan `git` yang sudah terpasang di komputer Anda. SSH, credential
helper, hook, dan tanda tangan commit berlaku sama seperti di terminal.

> Gitok belum dirilis. Untuk mencobanya, jalankan dari kode sumber.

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
Gunakan **Fetch** untuk memperbarui data remote. **Push all** mengirim commit
yang sudah ada di seluruh workspace.

## Smart Submodule Sync

Untuk memperbarui pointer sekaligus mengirim commit, pilih repo induk atau
salah satu submodule-nya. Buka **Smart Submodule Sync** lewat ikon folder
dengan dua panah di sidebar atau lewat Command Palette. Repo independen lain
di workspace tidak ikut.

1. Commit perubahan file di tiap repo lebih dulu. Gitok hanya membuat commit
   untuk pointer submodule. File lain yang sudah di-stage tetap di staging.
   Jika pointer sudah di-stage, commit atau unstage pointer itu dulu.
2. Periksa urutan, branch, tujuan push, dan hash yang akan dicatat. Contohnya,
   jika `app` memakai `libs` dan `libs` memakai `ui`, Gitok mengirim commit
   `ui` dahulu, mencatat dan mengirim perubahan di `libs`, lalu memperbarui
   `app`. Submodule yang belum diinisialisasi dilewati.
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

## Tampilan dan diff

Buka **Settings → Appearance** untuk memilih tema sistem, terang, atau gelap
dan ukuran teks. Seret pembatas sidebar atau daftar file untuk mengatur lebarnya.
Gitok menyimpan pilihan itu untuk sesi berikutnya.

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
