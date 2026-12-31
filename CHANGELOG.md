# Perubahan

Format berkas ini mengikuti [Keep a Changelog](https://keepachangelog.com/id/1.1.0/),
dan nomor versinya mengikuti [Semantic Versioning](https://semver.org/lang/id/).

Tulis dari sudut pandang pengguna, di bagian **Belum dirilis**. Saat merilis, ubah
judulnya menjadi nomor versi dan tanggal, lalu buat bagian kosong yang baru.

## Belum dirilis

### Ditambahkan

- Di **Remotes**, pilih GitLab.com atau GitLab yang dihosting sendiri untuk
  membaca issue, merge request, komentar, diff, dan status pipeline.

## [0.2.4] - 2026-12-30

### Ditambahkan

- Tinjau perubahan sintaks dengan Difftastic dan bandingkan usulan
  Mergiraf dengan draf penyelesaian konflik sebelum menyimpan.
- Periksa workflow dengan actionlint, ukuran repo dengan git-sizer, dan
  siapkan draf catatan rilis dengan git-cliff. Aktifkan tiap alat per repo.
- Telusuri regresi dengan bisect, bandingkan rangkaian commit, dan ekspor
  patch, arsip ZIP, atau Git bundle.

### Diperbaiki

- Paket yang berhasil dibuat tetap tersedia jika platform lain gagal.
  Pengulangan rilis hanya menambahkan berkas yang kurang. Paket macOS
  tanpa Developer ID diberi tanda `ad-hoc` dan dikecualikan dari update otomatis.
- Perbaikan instalasi dan rollback paket Linux serta akses alat Git di Flatpak.

## [0.2.3] - 2026-12-30

### Ditambahkan

- Paket macOS kini harus lolos penandatanganan Developer ID, notarization
  Apple, dan pemeriksaan Gatekeeper sebelum diterbitkan.
- **Local History** menyimpan perubahan file agar bisa dibandingkan dan
  dipulihkan. **Workspace Snapshots** menyimpan perubahan di staging
  dan working tree untuk beberapa repo sekaligus.
- Di workspace, cari riwayat lintas repo, lihat urutan commit, dan
  kelompokkan pull request berdasarkan tugas atau issue.
- **Update** mengunduh dan memeriksa paket yang sesuai sebelum membuka
  versi baru. Jika pemasangan gagal, Gitok mencoba memulihkan versi lama.
  Lihat [format yang didukung](docs/instalasi.md#update-dan-rollback).
- **Privasi AI** melindungi nama file sensitif dan aturan tambahan
  `gitok-sensitive` dari pengiriman ke agent. Pesan lokal **No AI**
  menonaktifkan transport Git saat menyusun pesan.
- Paket distribusi menyertakan lisensi Gitok dan pemberitahuan pihak ketiga.

- **Diff Theme** di Changes, perbandingan revisi dan Compare Files menyimpan
  tema khusus untuk area diff tanpa mengubah tema aplikasi atau posisi baca.
- **Compare Files** di halaman awal membandingkan dua file teks berdampingan
  tanpa membuka proyek. File dapat berasal dari repo berbeda atau dari luar Git.
- **Workspace Sessions** menyimpan proyek, tab, posisi review dan draf commit
  dalam sesi bernama. Saat dibuka, Gitok mengikuti branch aktif di disk tanpa
  checkout dan menawarkan pilihan jika draf berbeda.
- **Merge preview** di Branches menampilkan file yang akan berubah dan
  kemungkinan konflik. Jika branch berubah saat ditinjau, Gitok meminta
  persetujuan ulang sebelum merge.
- **External Diff** membuka salinan kedua versi file dari **Full Screen**.
  Pilih aplikasi pembanding di **Settings → External Diff Tool**.
- **Browse files…** di History membuka folder dan file pada commit pilihan
  serta membandingkannya dengan working tree tanpa checkout.
- **Daily Summary** membuat draf Markdown lokal dari commit hari ini dan
  perubahan terbuka di repo pilihan. Pengguna bisa mengedit dan menyalinnya
  atau meminta agent menyusun ulang teks yang sudah ditinjau.
- **Smart Workspace Sync** meninjau Pull, commit file di staging, pembaruan
  pointer dan Push untuk repo pilihan. Setujui setiap tahap secara terpisah.

- **Changelists** menyimpan daftar file per repo dan branch. Pindahkan file
  antardaftar, kelompokkan sisa perubahan dengan saran lokal, lalu buat
  commit per daftar tanpa mengubah staging file lain.
- Klik angka **↓** atau **↑** untuk melihat daftar commit dan diff
  sebelum Pull atau Push. Gitok menampilkan branch pembanding dan waktu
  Fetch yang diketahui, termasuk saat Push menuju fork.
- Buka repo di tab baru untuk berpindah tanpa kehilangan draf, pilihan
  file atau posisi baca diff di Changes. Repo dan worktree juga dapat
  dibuka di jendela terpisah.
- **All Changes** menampilkan perubahan lintas proyek atau grup sidebar.
  Tinjau diff, stage dan unstage dari daftar. Setiap repo memiliki draf
  dan hasil commit sendiri.
- Pilih **Lines…** di diff untuk stage atau unstage beberapa baris dengan
  mouse atau keyboard. Tinjau baris yang masuk commit sebelum menerapkan
  pilihan. Gitok meminta Anda memilih ulang jika diff berubah.
- **Settings → Agent** memeriksa program sebelum mengganti pilihan.
  Jika program hilang, perbaiki lokasinya melalui **Agent settings**.
  Auto Commit mempertahankan draf dan menawarkan pesan lokal.
- **Review changes** membuka file lokal yang berisiko tertimpa saat Switch,
  Pull atau Sync. Gitok tidak menjalankan autostash saat Pull atau Sync.
- Buka file konflik pertama, perbandingan hasil Fetch terakhir atau
  pengaturan Git langsung dari pesan terkait. Jika tujuan Push ambigu,
  **Review push target** membuka Remotes dan Sync berhenti sebelum Pull.
- Lihat kembali kegagalan Git dari ikon per repo di sidebar setelah
  berpindah tab. **Minimize** menyembunyikan pesan tanpa menghapusnya.
- Lihat author dan committer efektif di dekat draf atau di Remotes.
  Simpan acuan per workspace agar Gitok menandai identitas yang berbeda.

- **Remotes → Push to…** meninjau tujuan dan mengirim satu branch ke
  fork. Simpan tujuan per branch atau gunakan **Push once**. Jumlah
  commit keluar mengikuti tujuan Push, termasuk saat Pull dari repo lain.
- **Check remote** memeriksa hasil Push yang terputus tanpa mengirim
  ulang commit, termasuk repo yang menghentikan Push All. Push All dan
  Fetch All menyediakan **Show details** dan **Copy details**.
- Setelah Push, tinjau sumber dan tujuan **Open pull request…** sebelum
  membuka GitHub. Jika Push ditolak, lihat **Show details** untuk memilih
  remote lain atau membandingkan hasil Fetch terakhir.

- Periksa lokasi dan versi Git saat membuka aplikasi. Jika Git hilang,
  pilih program atau periksa lagi tanpa menutup Gitok. Panel GitHub
  memandu instalasi dan login GitHub CLI ketika diperlukan.

- Pilih remote GitHub untuk sumber Issues dan PR di **Remotes** tanpa
  mengubah konfigurasi Git. Baca issue, komentar, keputusan review,
  status CI, diff PR, dan antrean merge melalui GitHub CLI.
- Buka **Activity and Recovery** untuk memeriksa tindakan per repo dan
  reflog lokal. Tinjau commit sebelum membuat branch pemulihan.
- Pantau folder pilihan, beri ikon dan warna untuk repo, dan lihat ringkasan
  seluruh workspace di **Repository Dashboard**.
- Atur grup dan favorit di sidebar, cari repo, dan saring berdasarkan status.
  Tinjau target **Fetch all** atau **Push all** dan lihat hasil tiap repo.
- Pilih tema **Paper** atau **Midnight** di **Settings → Appearance**.
- Di **Changes**, tombol **Push** atau **Publish** kini bersebelahan dengan **Commit**.
- Bandingkan dua revisi di **History** dan saring daftar file berdasarkan
  path, ekstensi, atau jenis perubahan.
- Telusuri perubahan hingga ke submodule bertingkat dari **History** atau
  tinjau pasangan commit dari pratinjau **Smart Submodule Sync**.
- Buka pratinjau dengan **Space**, baca diff per kata dalam **Full Screen**,
  lalu tekan **Esc** untuk kembali ke tata letak semula.
- Geser pembatas diff, atur pelipatan baris dan warna sintaks, atau cari teks.
  Di layar penuh, tinjau seluruh file, perluas konteks, sembunyikan perubahan
  spasi atau gunakan peta mini untuk berpindah bagian.
- Telusuri kembali repo, commit dan diff dengan **Alt+Left** dan **Alt+Right**.
- Tandai file yang sudah ditinjau, buka kembali posisi baca, atau buka
  baris yang sama di editor pilihan.
- Saring Commit Graph dengan **Solo** dan **Hide** di menu commit.
- Setiap repo mengingat tab, lebar panel, posisi daftar dan diff Changes
  selama proyek tetap terbuka.
- Petunjuk berbeda untuk repo bersih, repo tanpa commit, submodule yang
  belum diinisialisasi, dan pencarian yang tidak menemukan hasil.
- Seret file untuk memasukkan atau mengeluarkannya dari staging. Tekan Esc untuk membatalkan.
- Klik kanan atau tekan **Shift+F10** untuk membuka menu tindakan pada repo,
  branch, commit, file dan bagian diff.
- Kerangka tampilan muncul bila pemuatan awal lambat. Saat refresh, daftar
  sebelumnya tetap terlihat sampai data baru siap.
- **Agent task…** di Worktrees meminta persetujuan untuk mengirim satu
  file dan instruksi ke agent. Hentikan proses atau tinjau hasil di worktree
  terpisah sebelum membuat commit dan menggabungkannya.
- **Resolve…** menampilkan kedua sisi konflik teks. Sunting hasilnya,
  bandingkan dengan tiap sisi, lalu tandai file selesai.
- **Edit history…** menyediakan cherry-pick, revert, dan rebase interaktif
  dengan pratinjau. Jika Git berhenti karena konflik, buka **Changes**
  untuk melanjutkan atau membatalkan operasi.
- **Code review** di Changes menampilkan temuan agent per file dan baris
  setelah Anda menyetujui pengiriman diff. Isi file, staging, dan draft
  commit tetap utuh.
- **Group staged…** membagi perubahan di staging menjadi beberapa commit.
  Ubah pesan, pindahkan file, atau lewati file sebelum menyetujui rencana.
- **Commit message preferences** menyimpan bahasa dan format pesan,
  instruksi untuk Auto Commit, serta lokasi program tiap agent.
- **Smart Submodule Sync** di sidebar dan Command Palette. Tinjau branch,
  tujuan push, dan perubahan pointer dari submodule terdalam sampai repo
  induk. Jika proses terhenti, lihat hasil tiap langkah dan tinjau ulang
  pekerjaan yang tersisa.
- Grafik commit di **History** memperlihatkan branch, tag, dan merge.
  Pilih **All branches** untuk menyertakan branch yang belum digabung.
- **File history** mengikuti perubahan nama file dan membuka diff tiap
  revisi. Di **Blame**, pilih baris untuk melihat commit yang terakhir
  mengubahnya.

### Diperbaiki

- Penolakan Push ke fork tetap menampilkan alasan dari fork saat repo
  tim punya commit baru. Gitok memeriksa kesesuaian tujuan sebelum
  menyarankan Pull.
- Detail kegagalan Git menyamarkan pola kredensial umum. Gunakan
  **Show details** dan **Copy details** untuk meninjau dan menyalin
  laporan, atau **Check again** untuk membaca ulang repo lokal.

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
