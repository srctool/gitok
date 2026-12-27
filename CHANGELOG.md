# Perubahan

Format berkas ini mengikuti [Keep a Changelog](https://keepachangelog.com/id/1.1.0/),
dan nomor versinya mengikuti [Semantic Versioning](https://semver.org/lang/id/).

Tulis dari sudut pandang pengguna, di bagian **Belum dirilis**. Saat merilis, ubah
judulnya menjadi nomor versi dan tanggal, lalu buat bagian kosong yang baru.

## Belum dirilis

### Ditambahkan

- **Smart Submodule Sync** di sidebar dan Command Palette. Tinjau branch,
  tujuan push, dan perubahan pointer dari submodule terdalam sampai repo
  induk. Jika proses terhenti, lihat hasil tiap langkah dan tinjau ulang
  pekerjaan yang tersisa.
- Grafik commit di **History** memperlihatkan branch, tag, dan merge.
  Pilih **All branches** untuk menyertakan branch yang belum digabung.
- **File history** mengikuti perubahan nama file dan membuka diff tiap
  revisi. Di **Blame**, pilih baris untuk melihat commit yang terakhir
  mengubahnya.

## [0.2.1] - 2026-12-27

Gitok kini tersedia untuk Windows dan Linux, selain macOS. Halaman rilis memuat installer, paket portable, dan paket update untuk sistem itu.

## [0.2.0] - 2026-12-27

Fondasi Smart Submodule Sync: Gitok menyusun rencana commit pointer dan push dari submodule terdalam sampai repo induk. Tampilan dan tombolnya menyusul.

## [0.1.0] - 2026-12-27

Rilis pertama.

### Ditambahkan

- Membuka proyek dan menampilkan semua submodule-nya, termasuk yang bertingkat.
- Daftar proyek yang terakhir dibuka, dengan favorit di atas. Buka lewat nama proyek
  di kiri bawah. Saat dijalankan, Gitok membuka proyek terakhir, kecuali Anda memilih
  **Project list** di Settings. Folder yang dipindahkan ditandai dan bisa ditunjuk
  ulang tanpa kehilangan favoritnya.
- Seret folder ke jendela untuk membukanya, atau file di dalamnya.
- Saat berpindah proyek di jendela yang sama, Gitok mengingat submodule terakhir
  dan draf pesan commit tiap repo. Operasi yang masih berjalan tetap terlihat
  di sidebar. Jika **Push all** gagal, Anda bisa kembali ke proyek asal dari
  pesan galat untuk mencoba lagi.
- Tombol di sebelah nama repo untuk membukanya di Finder, File Explorer, atau
  pengelola file Linux, serta di terminal dan editor. Yang dipakai bisa dipilih di
  Settings dari yang terpasang di komputer Anda.
- Command Palette lewat **⌘K** atau **Ctrl+K** untuk menjalankan tindakan,
  mencari file, dan membuka commit berdasarkan pesan atau hash.
- Kabar keberhasilan di footer dan sidebar hilang sendiri setelah empat detik.
  Pesan kegagalan tetap tersedia untuk diperiksa.
- Pilihan tema sistem, terang, atau gelap dan ukuran teks di **Settings**.
  Lebar sidebar dan daftar file tersimpan saat pembatas dilepas.
- Diff teks satu kolom atau berdampingan, serta perbandingan gambar PNG,
  JPEG, GIF, dan WebP sebelum dan sesudah perubahan.
- **Amend** dan **Undo last commit** dari History atau Command Palette.
  Tinjau pesan, file yang akan disertakan, dan peringatan untuk commit yang
  sudah dibagikan. Undo mempertahankan staging, file kerja, dan draf yang ada.
- Diff per file, stage dan unstage per file maupun per bagian, serta commit.
- Tombol panah untuk berpindah file atau repo. Saat file di-stage per bagian,
  posisi baca dan fokus keyboard pindah ke bagian berikutnya.
- Auto Commit: satu klik mengisi kotak pesan commit. Anda memeriksanya, mengubahnya
  bila perlu, lalu menekan Commit sendiri. Pesannya disusun Gitok, atau oleh Claude,
  OpenCode, atau Hermes, dari perubahan yang di-stage. Bila belum ada, dari semua
  perubahan kecuali file baru.
- Keterangan tahap yang sedang berjalan, lalu hasilnya di tempat yang sama:
  misalnya hash commit yang baru dibuat. Push all menyebut urutannya, dan
  kegagalannya tetap terlihat sampai Anda menanganinya.
- Fetch all, Push all, dan Auto Commit all untuk semua repo di workspace, lewat
  tombol ikon di sidebar. Auto Commit all menampilkan repo mana saja yang siap,
  membiarkan pilihannya diubah, dan mengisi pesan yang dipilih saja. Repo yang
  gagal atau belum terisi disebut namanya.
- Perubahan dari editor atau terminal muncul sendiri, tanpa memindahkan file yang
  dibuka, posisi baca, atau pesan yang sedang ditulis.
- Auto Fetch, bila dinyalakan di Settings, memeriksa commit baru setiap 5, 15, atau
  60 menit. Tidak pernah meminta kata sandi, dan mengalah pada yang Anda kerjakan.
- Settings untuk yang tampil saat Gitok dijalankan, Auto Fetch, gerak, terminal,
  editor, dan agent, lewat tombol gerigi atau ⌘, (Ctrl+, di Windows dan Linux). Bila
  sistem Anda sudah meminta gerak dikurangi, Gitok mengikutinya.
- Discard dengan konfirmasi. File baru dipindah ke Trash atau Recycle Bin, bukan
  dihapus. Bila gagal di tengah jalan, Gitok menyebut nasib setiap file.
- Fetch, pull, push, sync, dan push semua repo dengan submodule lebih dulu. Bila
  branch atau commit-nya berubah selagi menunggu, Gitok berhenti dan memberi tahu.
- Membatalkan fetch, push, commit, dan pull yang belum mengubah file. Lama
  berjalannya ditampilkan setelah sepuluh detik.
- Pertanyaan sebelum keluar saat masih ada yang dikerjakan.
- Pemberitahuan saat merge, rebase, cherry-pick, atau revert belum selesai,
  beserta langkah berikutnya.
- Pintasan untuk commit, membuka folder, dan memuat ulang. Bila belum bisa
  commit, alasannya ditampilkan.
- Riwayat commit, ganti dan buat branch, worktree, serta stash.
- Salin nama branch dari **Branches** atau hash lengkap dari detail commit.
  **Check out…** di **History** membuka versi lama tanpa memindahkan branch.
  Gitok menjelaskan detached HEAD sebelum Anda menyetujui dan mengingatkan
  cara menyimpan pekerjaan di branch baru.
- Ubah nama, gabungkan, dan hapus branch dari daftar branch. Ubah nama membuka
  dialog kecil. Menggabungkan menyeret branch ke branch yang sedang dibuka; bila
  bentrok, bereskan file di editor lalu commit seperti biasa. Menghapus selalu
  menanyakan dulu, dan hanya menghapus branch yang sudah tergabung.
- **Clone** dan **Initialize** di **Projects**. Clone dari URL HTTPS atau SSH ke
  folder kosong atau subfolder baru, dengan nama yang disarankan dari URL.
  Folder yang sudah berisi file tidak diubah. Clone bisa dibatalkan, dan repo
  dibuka serta masuk daftar proyek setelah berhasil.
- Tab **Remotes** menampilkan alamat fetch dan tujuan push yang berbeda.
  Tambahkan remote, konfirmasi penggantian alamat, atau hapus remote dari
  repo lokal. Gitok memeriksa ulang alamat sebelum mengubah atau menghapusnya.
- **Settings → Git** menyimpan pilihan executable Git dan strategi untuk
  Pull dan Sync. Pilih konfigurasi Git, merge, rebase, atau fast-forward saja.
- **Projects → New workspace…** menyimpan beberapa repo independen dalam satu
  daftar. Tambahkan folder secara manual atau pilih hasil pemindaian. **Edit…**
  mengganti nama dan anggota tanpa mengubah file repo.
- Sidebar menghitung tiap path yang berubah sekali, termasuk perubahan yang
  sebagian sudah di-stage. Rincian tiap repo juga menunjukkan commit masuk
  dan keluar. Submodule yang dipilih bersama induknya muncul sekali.
- Penanda di sidebar saat ada versi baru.
- Tampilan terang dan gelap yang mengikuti sistem. Yang ditunjuk, dipilih, dan
  difokus dengan keyboard terlihat berbeda.
- Gitok Dev untuk build lokal, terpisah dari Gitok yang terpasang.
