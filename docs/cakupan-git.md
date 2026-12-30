# Cakupan masalah Git di Gitok

## Fase C · Diagnosis dan pemulihan

[Kelima tes anomali](../crates/gitok-core/tests/anomalies.rs) memakai repo sementara. Jalankan dengan `cargo test --locked -p gitok-core --test anomalies`. Pengujian awal lulus pada macOS dengan Git 2.51.0 tanggal 30 Desember 2026.

| Gejala | Dampak | Pemulihan yang diuji |
| --- | --- | --- |
| Git menolak kepemilikan dengan `dubious ownership` | Workspace gagal dibuka sebelum status terbaca. | Periksa pemilik dan asal repo. Hanya bila direktori dipercaya, izinkan path absolut itu saja melalui `safe.directory`. Tes menyimulasikan penolakan di proses anak dan memakai konfigurasi global sementara. Konfigurasi repo tetap utuh. |
| Fetch gagal memperbarui ref setelah `topic` berganti menjadi `topic/new` | Ref lama menghalangi nama baru. HEAD dan draf tetap utuh. | Periksa `git ls-remote --heads origin refs/heads/topic` dan `git remote prune --dry-run origin`. Setelah memastikan semua kandidat usang, jalankan `git remote prune origin` lalu Fetch. Tes memeriksa hash tujuan baru. |
| Blob dasar hilang | Diff tidak dapat dibaca walau file kerja masih ada. | Pulihkan objek yang sama dari cadangan tepercaya. Jalankan `git fsck --full`, buka lagi diff dan cocokkan hash indeks. Tes memakai satu objek lepas dan mempertahankan edit lokal. |
| Diff hanya menunjukkan mode 100644 ke 100755 | Commit akan menambah izin eksekusi meski isi identik. | Tinjau mode di diff staged. Unstage mengembalikan mode indeks. Tes memakai `git update-index --chmod=+x` dan `core.filemode=false` agar tidak bergantung pada sistem file. |
| Edit hilang dari Changes saat flag indeks aktif | Status bisa tampak bersih. Huruf `h` atau `S` muncul pada `git ls-files -v`. | Periksa konfigurasi sparse checkout dahulu. Di luar sparse checkout, hapus hanya flag yang sesuai dengan `git update-index --no-assume-unchanged -- file` atau `git update-index --no-skip-worktree -- file`. Periksa diff sebelum Stage. Flag file lain tetap utuh. |

### Verifikasi lintas platform · 30 Desember 2026

[CI da89824](https://github.com/srctool/gitok/actions/runs/52682947007) lulus 11 dari 11 job. Core diuji dengan Git runner dan [Git minimum](../scripts/test-minimum-git.sh). Setiap kelompok GUI tambahan memakai Git runner dan repositori sementara.

| Platform | Core | App dan jendela |
| --- | --- | --- |
| macOS 15 | [2.56.1 dan 2.38.0](https://github.com/srctool/gitok/actions/runs/52682947007/job/163041241556) | [App](https://github.com/srctool/gitok/actions/runs/52682947007/job/163041240238), [alur utama dan 61 pemeriksaan](https://github.com/srctool/gitok/actions/runs/52682947007/job/163043138117) lulus. |
| Ubuntu 24.04 | [2.56.1 dan 2.38.0](https://github.com/srctool/gitok/actions/runs/52682947007/job/163041240301) | [App](https://github.com/srctool/gitok/actions/runs/52682947007/job/163041240235), [X11 dan 61 pemeriksaan](https://github.com/srctool/gitok/actions/runs/52682947007/job/163043138246), [alur utama Wayland](https://github.com/srctool/gitok/actions/runs/52682947007/job/163043138138) lulus. |
| Windows 2025 | [2.56.1.windows.2 dan MinGit 2.38.0.windows.1](https://github.com/srctool/gitok/actions/runs/52682947007/job/163041240280) | [App](https://github.com/srctool/gitok/actions/runs/52682947007/job/163041240220), [alur utama dan 61 pemeriksaan](https://github.com/srctool/gitok/actions/runs/52682947007/job/163043138302) lulus. |

Enam skenario tambahan menguji pemulihan operasi terputus, pemeriksaan ulang Push anak, Repository Health, Commit yang ditolak, upstream dan alur harian hingga lima klik. Rincian per pemeriksaan tersedia di langkah **Check recovery and the five-click workflow**. Tes GUI dengan Git minimum, enam skenario tambahan di Wayland, gangguan jaringan nyata dan aturan server privat belum diuji dalam matriks ini.

## Kondisi awal sebelum fase A dan B

Audit lokal atas `c02321d` pada macOS dengan Git 2.51.0. Dasar penilaian adalah perilaku aplikasi, tes yang dijalankan, dan 16 kondisi di [UX-19](../NEXT.md#ux-19-penanganan-anomali-git). Daftar ini tidak mengukur frekuensi masalah yang dialami pengguna.

**Alur harian utama sudah tersedia. Risiko terbesar muncul saat Gitok akan menulis ke disk dan kondisi lokal berbeda dari yang ditinjau.** Dalam uji terpisah, file yang diabaikan bisa tertimpa, commit bisa masuk ke repo atau branch lain, dan Discard bisa membuang edit yang lebih baru.

**Langkah pencegahan saat audit awal**, cadangkan file lokal penting yang diabaikan sebelum Pull atau Merge jika branch sumber melacak path yang sama. Hindari mengubah branch, staging atau lokasi repo dari alat lain saat Commit menunggu. Sesudah menyelesaikan konflik, periksa diff staged sebelum commit.

[Temuan dan cara mengulang](#enam-temuan-yang-bisa-diulang) · [14 masalah sehari-hari](#masalah-sehari-hari) · [16 kondisi UX-19](#pemeriksaan-16-kondisi-ux-19) · [Kebutuhan yang masih terbuka](#kebutuhan-yang-masih-terbuka) · [Verifikasi](#verifikasi)

| Kelompok UX-19 | Teruji | Sebagian | Ada celah | Total |
| --- | ---: | ---: | ---: | ---: |
| P0 · Pekerjaan lokal dan operasi yang terputus | 3 | 4 | 3 | 10 |
| P1 · Akses, konfigurasi, dan lokasi repo | 2 | 2 | 2 | 6 |
| **Total** | **5** | **6** | **5** | **16** |

- **Teruji** berarti ada tes untuk respons dan langkah lanjut utama pada kondisi tersebut.
- **Sebagian** berarti ada perlindungan, tetapi diagnosis, pemulihan, atau bukti ujinya masih terbatas.
- **Ada celah** berarti setidaknya satu variasi menghasilkan perilaku keliru dalam uji tambahan. Enam temuan mencakup lima kondisi karena Commit dan Discard sama-sama masuk kategori pratinjau yang sudah kedaluwarsa.

## Enam temuan yang bisa diulang

Urutan berikut mengikuti dampak yang diamati. Prioritas di sini adalah rekomendasi audit. Kategori awal UX-19 tetap dicatat di tabel berikutnya. Semua percobaan memakai data buatan di repo sementara.

### 1. P0 · Pull dan Merge bisa menimpa file yang diabaikan

Repo lokal punya `local.txt` berisi `private` yang belum dilacak. Branch sumber menambahkan file bernama sama berisi `incoming`. Percobaan diulang di repo baru untuk setiap kombinasi. Aturan ignore hanya ditulis di repo penerima, tanpa commit. Untuk dua Pull terakhir, branch lokal juga punya commit sendiri pada file lain.

| Operasi | Tanpa aturan ignore | Diabaikan di `.gitignore` | Diabaikan di `.git/info/exclude` |
| --- | --- | --- | --- |
| Switch | Berhenti, isi utuh | Berhenti, isi utuh | Berhenti, isi utuh |
| Merge setelah pratinjau, fast-forward | Berhenti, isi utuh | **Tertimpa** | **Tertimpa** |
| Pull dengan Fast-forward only | Berhenti, isi utuh | **Tertimpa** | **Tertimpa** |
| Pull dengan Merge, riwayat bercabang | Berhenti, isi utuh | **Tertimpa** | **Tertimpa** |
| Pull dengan Rebase, riwayat bercabang | Berhenti, isi utuh | **Tertimpa** | **Tertimpa** |

[Switch](../crates/gitok-core/src/branches.rs#L124) memakai `--no-overwrite-ignore`. [Merge](../crates/gitok-core/src/branches.rs#L366) tidak memakai perlindungan itu. Pada [Pull](../crates/gitok-core/src/remote.rs#L185), pemeriksaan fast-forward memakai [read-tree](../crates/gitok-core/src/git.rs#L320), sedangkan [pemeriksaan riwayat bercabang](../crates/gitok-core/src/remote.rs#L226) mengecualikan file yang diabaikan.

**Kriteria lulus** · Semua sel mempertahankan isi lokal, HEAD dan staging. Jika ada benturan, sebutkan path dan minta pengguna memindahkan atau mencadangkan file. Fetch boleh memperbarui referensi remote. Tambahkan pengujian untuk Sync dan Smart Workspace Sync sebelum menyatakan jalur tersebut aman.

### 2. P0 · Commit repo anak bisa masuk ke repo induk

Siapkan dua repo bersarang dengan identitas sama dan staging berbeda. Antrekan Commit biasa di repo anak, lalu pindahkan `.git` anak sebelum eksekusi. [Pemeriksaan akar repo](../crates/gitok-core/src/status.rs#L255) menolak path tersebut saat dipanggil langsung. Namun [pekerjaan Commit biasa](../crates/gitok-app/src/app/queue.rs#L793) tetap berhasil dan HEAD induk berubah. Commit berisi staging induk.

**Kriteria lulus** · Periksa kembali akar repo dan worktree tepat sebelum menulis. Jika target hilang atau berubah, hentikan aksi dan pertahankan HEAD, staging, serta draf. Uji juga Stage, Unstage, Discard dan submodule yang memakai file `.git`.

### 3. P0 · Commit biasa bisa merekam isi atau branch yang belum ditinjau

Antrekan commit di `main` dengan isi staged `reviewed`. Sebelum giliran eksekusi, lakukan satu perubahan dari luar Gitok. Uji [jalur antrean](../crates/gitok-app/src/app/operations.rs#L118) dengan dan tanpa [pemeriksaan ulang](../crates/gitok-app/src/app/queue.rs#L634) yang dipakai All Changes.

| Perubahan setelah permintaan | Changes biasa | Dengan pemeriksaan All Changes |
| --- | --- | --- |
| Ganti isi staged menjadi `outside` | Commit berisi `outside` | Berhenti, HEAD tetap |
| Pindah ke `other` pada commit yang sama | Commit masuk ke `other` | Berhenti, HEAD tetap |

**Kriteria lulus** · Kedua jalur berhenti jika branch, HEAD atau staging berubah di luar permintaan pengguna. Tetap dukung Stage lalu Commit yang sengaja diantrekan berurutan. Pertahankan draf dan arahkan pengguna ke diff terbaru. Gunakan [tes antrean](../crates/gitok-app/src/app/queue/tests.rs#L908) sebagai pembanding.

### 4. P0 · Discard bisa menghapus edit baru dengan metadata sama

Tampilkan perubahan file terlacak berisi `one`. Ganti dengan `two` dan kembalikan waktu modifikasi persis seperti semula. [Status](../crates/gitok-core/src/status.rs#L160) menghasilkan penanda yang sama. [Discard seluruh file](../crates/gitok-core/src/discard.rs#L38) berhasil dan mengembalikan isi dari index. Edit `two` hilang. Ini berbeda dari [kasus edit biasa](../crates/gitok-core/tests/parts.rs) yang sudah ditolak.

**Kriteria lulus** · Validasi isi yang disetujui sebelum membuang file. Bila isi berubah atau tidak bisa diverifikasi, pertahankan file dan minta tinjauan baru. Uji juga Discard All dengan satu file yang berubah.

### 5. P0 · Mark as resolved bisa memasukkan penanda konflik ke staging

Dengan penanda standar lengkap, [Conflict Resolver](../crates/gitok-core/src/conflict.rs#L124) dan [Mark as resolved](../crates/gitok-core/src/index.rs#L106) sama-sama menolak. Dengan `conflict-marker-size=5`, atau saat hanya penanda pembuka standar yang dihapus, pratinjau resolver menolak tetapi [aksi langsung](../crates/gitok-app/src/app/changes.rs#L568) berhasil. Jumlah konflik menjadi nol padahal penanda masih ada di index.

**Kriteria lulus** · Terapkan pemeriksaan penanda yang konsisten di kedua jalur, termasuk dari menu klik kanan. Pertahankan dukungan untuk resolusi berupa penghapusan file dan [garis judul Markdown](../crates/gitok-core/tests/conflict.rs).

### 6. P1 · Referensi lokal hilang dianggap belum terbit

Pada clone yang sudah melacak `origin/main`, hilangkan hanya referensi lokal `refs/remotes/origin/main`. Biarkan konfigurasi upstream dan branch di remote lokal tetap utuh. [Status](../crates/gitok-core/src/status.rs#L328) menghasilkan `upstream=None` dan `outgoing=None`. [Check remote](../crates/gitok-core/src/remote/destination.rs#L325) menemukan commit tersebut. Dalam kondisi ini [header](../crates/gitok-app/src/app/page.rs#L240) menyatakan *not on the remote yet* dan [toolbar](../crates/gitok-app/src/app/page.rs#L65) menawarkan Publish.

**Kriteria lulus** · Bedakan belum dikonfigurasi, referensi lokal belum tersedia, dan branch yang dipastikan tidak ada di server. Saat belum pasti, tawarkan Fetch atau Check remote dan pertahankan konfigurasi upstream.

## Masalah sehari-hari

| Pertanyaan pengguna | Jalur di Gitok | Batas yang perlu diketahui | Bukti |
| --- | --- | --- | --- |
| Bagaimana mulai dari folder lama atau repo kosong? | Open, Clone, Init dan commit pertama | Clone menolak folder tujuan berisi file. Init menjaga file lama tetap di luar staging. | [Create](../crates/gitok-core/tests/create.rs) · [Changes](../crates/gitok-core/tests/changes.rs) |
| Apa saja yang berubah sejak tadi? | Changes, diff, Auto Refresh, All Changes | Satu file bisa punya versi staged dan unstaged yang berbeda. Diff besar dibatasi. | [Versi file](../crates/gitok-core/tests/versions.rs) · [Pemantauan](../crates/gitok-core/tests/watching.rs) |
| Bagaimana kalau hanya sebagian baris yang siap? | Stage dan Unstage per file, hunk atau baris | Pilihan baris kedaluwarsa ditolak. Untuk commit biasa yang menunggu, lihat temuan 3. | [Seleksi parsial](../crates/gitok-core/tests/parts.rs) |
| Bagaimana memisahkan dua pekerjaan yang bercampur? | Changelists, Group staged, Selective Stash | Hasil commit kelompok bisa berhasil sebagian. Tinjau hash yang sudah dibuat dan sisa staging. | [Pengelompokan](../crates/gitok-core/tests/grouping.rs) · [Stash](../crates/gitok-core/tests/stashes.rs) |
| Bagaimana menyela pekerjaan lalu melanjutkannya? | Stash, Apply, Pop atau worktree lain | Pop yang berkonflik menyisakan stash. Repo tanpa commit belum bisa memakai Stash. | [Stash](../crates/gitok-core/tests/stashes.rs) · [Worktree](../crates/gitok-core/tests/trees.rs) |
| Bisa membatalkan edit yang belum di-commit? | Discard per file atau hunk, Trash untuk file baru | Discard file terlacak kembali ke index. Riwayat edit lokal belum tersedia. Lihat temuan 4. | [Discard](../crates/gitok-core/src/discard.rs) · [Tes](../crates/gitok-core/tests/parts.rs) |
| Salah pesan, lupa satu file, atau salah commit terakhir? | Amend, Undo last commit, Revert | Undo mempertahankan index dan file kerja. Peringatan publikasi memakai referensi lokal. Tinjau Revert untuk perubahan yang sudah dibagikan. | [Revisi](../crates/gitok-core/tests/revision.rs) · [Revert](../crates/gitok-core/tests/replay.rs) |
| Bagaimana memindahkan pekerjaan ke branch lain? | Create branch, Switch, Cherry-pick, Worktrees | Periksa file lokal yang bertabrakan dan branch yang dipakai worktree lain. | [Branch](../crates/gitok-core/tests/branches.rs) · [Cherry-pick](../crates/gitok-core/tests/replay.rs) |
| Siapa mengubah baris ini? Apa isi file sebelum rename? | History, Blame, Find commits, Browse dan Compare | Blame membaca isi yang sudah di-commit. Riwayat file mengikuti rename. | [Riwayat](../crates/gitok-core/tests/file_history.rs) · [Pencarian](../crates/gitok-core/tests/search.rs) |
| Apa yang masuk dan keluar saat sinkronisasi? | Fetch, Incoming dan Outgoing, Pull, Push, Sync | Periksa waktu fetch. Sumber Pull bisa berbeda dari tujuan Push. Perhatikan temuan 1 dan 6. | [Remote](../crates/gitok-core/tests/remotes.rs) · [Strategi](../crates/gitok-core/tests/remote_config.rs) |
| Bagaimana mengirim ke fork tanpa mengubah upstream tim? | Remotes → Push to… → Push once atau Remember for this branch | Publish & track memasang upstream. Review push dan Check remote branch membantu saat hitungan tidak diketahui. | [Tujuan](../crates/gitok-core/src/remote/destination.rs) · [Tes](../crates/gitok-core/tests/remotes.rs) |
| Bisa merapikan commit dan menyelesaikan konflik? | Merge preview, Edit history, Resolve, Continue, Abort | Pull dengan rebase yang berkonflik dibatalkan dan diarahkan ke terminal. Rebase interaktif punya alur Continue sendiri. Lihat temuan 5. | [Pull](../crates/gitok-core/tests/remotes.rs) · [Rebase](../crates/gitok-core/tests/replay.rs) |
| Bagaimana menemukan commit setelah reset atau branch terhapus? | History → Activity → Local reflog → Recover | Membuat branch baru jika objek masih tersedia. Edit yang belum direkam Git tidak dijamin bisa dipulihkan. | [Pemulihan](../crates/gitok-core/tests/recovery.rs) · [Activity](../crates/gitok-app/src/app/activity.rs) |
| Bagaimana menangani banyak repo, submodule atau monorepo? | Workspace, Push All, Smart Sync, Sparse Checkout | Periksa hasil per repo. Perubahan lintas repo tidak dibatalkan serentak. Sparse Checkout mendukung mode cone. | [Sync](../crates/gitok-core/tests/submodule_sync.rs) · [Sparse](../crates/gitok-core/tests/sparse.rs) |

## Pemeriksaan 16 kondisi UX-19

### P0 · Pekerjaan lokal dan operasi yang terputus

| Kondisi | Status | Yang sudah ditangani dan yang masih perlu diuji |
| --- | --- | --- |
| File, index, HEAD atau tujuan berubah setelah pratinjau | **Ada celah** | [Hunk](../crates/gitok-core/tests/parts.rs), [Amend dan Undo](../crates/gitok-core/tests/revision.rs), serta [tujuan Push](../crates/gitok-core/tests/remotes.rs) diperiksa lagi. Commit biasa dan Discard masih punya celah pada temuan 3 dan 4. |
| Pull atau Switch akan menimpa file lokal | **Ada celah** | [Perubahan terlacak dan file baru biasa](../crates/gitok-core/tests/remotes.rs#L1045) dilindungi. File yang diabaikan bisa tertimpa saat Pull dan Merge pada temuan 1. |
| Git sedang bekerja atau `index.lock` tertinggal | **Teruji** | [Lock lama](../crates/gitok-core/tests/interrupted.rs) ditampilkan tanpa dihapus. [Changes](../crates/gitok-app/src/app/changes.rs#L321) menyediakan Check again. Draf dan diff tetap dapat dipakai. |
| Disk penuh, izin tulis ditolak, index rusak | **Sebagian** | [Git tiruan](../crates/gitok-core/tests/program.rs) menolak penulisan saat Stage. [Index rusak](../crates/gitok-core/tests/interrupted.rs) tidak dibangun ulang. Belum membuktikan hasil saat disk penuh di tengah penulisan banyak file. |
| Konflik termasuk sesudah menerapkan stash | **Ada celah** | [Pop](../crates/gitok-core/tests/stashes.rs) mempertahankan stash saat konflik. [Resolver](../crates/gitok-core/tests/conflict.rs) menolak edit usang. File biner, symlink, teks non-UTF-8 dan file di atas 512 KiB menggunakan editor luar. Lihat temuan 5. |
| Konflik selesai tetapi operasi Git masih aktif | **Teruji** | [Operasi aktif](../crates/gitok-core/tests/ongoing.rs) menentukan langkah berikutnya. Merge dituntaskan dengan Commit. [Continue dan Abort](../crates/gitok-core/tests/replay.rs) tersedia untuk rebase, cherry-pick dan revert. `git am` mendapat panduan terminal. |
| Push ke fork berubah, ambigu atau salah hitung | **Teruji** | [Tujuan Push](../crates/gitok-core/tests/remotes.rs) diperiksa terpisah dari sumber Pull. URL atau refspec jamak membatasi Quick Push. Sync berhenti sebelum Pull jika tujuan ambigu. |
| Push ditolak atau Pull tidak bisa fast-forward | **Sebagian** | [Fast-forward only](../crates/gitok-core/tests/remote_config.rs) berhenti saat riwayat bercabang. [Push yang ditolak](../crates/gitok-core/src/remote.rs#L423) bisa memperbarui upstream yang cocok. Untuk fork, Compare last fetch bergantung pada data lokal yang bisa usang. |
| Commit atau Push terputus, hasil belum pasti | **Sebagian** | [Putus koneksi sebelum dan sesudah penerimaan](../crates/gitok-core/tests/push_disconnect.rs) diuji tanpa pengiriman ulang. [Check remote](../crates/gitok-app/src/app/push_check.rs) tersedia pada laporan Push. Setelah aplikasi ditutup paksa, [pemulihan](../crates/gitok-app/src/app/sessions/recovery.rs#L121) menyimpan operasi dan HEAD, tetapi tidak menyimpan target Push lengkap untuk verifikasi ulang. |
| Push All atau Smart Submodule Sync berhenti sebagian | **Sebagian** | [Push All](../crates/gitok-app/src/app/operations.rs#L513) bisa memeriksa target gagal. [Smart Sync](../crates/gitok-app/src/app/submodule_sync.rs#L195) berhenti dan menyediakan Review remaining steps. Belum ada bukti pemeriksaan remote yang setara saat push submodule diterima lalu koneksi putus. |

### P1 · Akses, konfigurasi, dan lokasi repo

| Kondisi | Status | Yang sudah ditangani dan yang masih perlu diuji |
| --- | --- | --- |
| Detached HEAD atau branch dipakai worktree lain | **Teruji** | [Changes](../crates/gitok-app/src/app/changes.rs#L296) mendahulukan operasi aktif. Ada panduan membuat branch, penanda worktree pemilik dan [perlindungan commit yang belum punya branch](../crates/gitok-core/tests/branches.rs). |
| Tanpa upstream, referensi hilang atau banyak remote | **Ada celah** | Publish dan pemilihan remote tersedia. Data lokal yang hilang masih bisa menghasilkan kesimpulan keliru pada temuan 6. |
| Jaringan, autentikasi, akses ditolak atau branch dilindungi | **Sebagian** | Ada [petunjuk untuk kredensial dan SSH](../crates/gitok-core/src/git.rs#L252) serta [tes penolakan server](../crates/gitok-core/tests/remotes.rs#L414). Sebagian diagnosis bergantung pada teks Git. Peringatan lokal sebelum Commit atau Push ke branch terlindungi masih di FEAT-54. |
| Identitas belum lengkap, signing atau hook gagal | **Sebagian** | [Identitas efektif](../crates/gitok-app/src/app/identity.rs), [pemeriksaan ulang](../crates/gitok-app/src/app/queue/tests.rs#L890) dan [draf saat hook menolak](../crates/gitok-app/src/app/flows.rs#L1313) tersedia. Petunjuk signing hanya mengenali pesan tertentu. Perlu uji perbaikan identitas dan signing sampai commit berhasil. |
| Git CLI atau GitHub CLI tidak tersedia | **Teruji** | [Git hilang, versi lama atau izin eksekusi](../crates/gitok-core/tests/program.rs) dan [gh tidak tersedia](../crates/gitok-core/tests/hosting.rs) diuji. Commit dan Push lokal ke fork tetap bisa dilakukan tanpa gh. |
| Folder berpindah atau repo tidak bisa dibaca | **Ada celah** | [Membuka workspace](../crates/gitok-core/tests/workspaces.rs) melindungi anggota yang hilang. Repo anak yang kehilangan `.git` ketika commit menunggu masih berisiko. Dampaknya naik ke P0 pada temuan 2. |

## Kebutuhan yang masih terbuka

| Masalah | Cakupan saat ini | Rencana terkait |
| --- | --- | --- |
| Mengapa file saya tidak muncul? Mengapa file yang sudah diabaikan masih dilacak? | Belum ada penjelasan aturan ignore per path atau alur Ignore & Stop Tracking. Melindungi file lokal saat Pull tetap bisa dikerjakan terpisah. | [FEAT-32](../NEXT.md#alat-kerja-git) |
| Bisakah saya memulihkan isi file sebelum Discard atau sebelum banyak repo berubah? | Reflog menolong untuk commit yang masih tersedia. Pemulihan sesi mengembalikan draf dan tampilan. Belum ada riwayat umum isi file atau snapshot workspace. | [FEAT-24 dan FEAT-25](../NEXT.md#riwayat-lokal-dan-snapshot) |
| Bisakah Gitok mengingatkan sebelum saya commit ke main atau mengirim rahasia? | Ada perlindungan pada [cleanup](../crates/gitok-core/src/cleanup.rs) dan [stack](../crates/gitok-core/src/stack.rs). Penyaringan pesan galat tidak memindai isi staging. | [FEAT-54](../NEXT.md#operasi-git-sehari-hari) · [FEAT-77](../NEXT.md#integrasi-dengan-program-tambahan) |
| Apa penyebab sinkronisasi macet di beberapa repo? | Ada indikator masalah per repo, rincian galat dan Activity. Belum ada pemeriksaan terpadu untuk konfigurasi, upstream, operasi aktif dan submodule. | [FEAT-33](../NEXT.md#alat-kerja-git) |
| Bagaimana mengelola LFS, menerbitkan tag, mencari commit penyebab regresi atau bertukar patch? | Dukungan alat yang telah terpasang dan tampilan tag belum mencakup alur pengelolaan tersebut. | [FEAT-29, FEAT-30, FEAT-31 dan FEAT-35](../NEXT.md#alat-kerja-git) |

**Urutan kerja yang disarankan** · Dahulukan perlindungan isi file dan target operasi pada temuan 1–4. Samakan validasi konflik pada temuan 5, lalu perbaiki status upstream pada temuan 6. Sesudah itu, jadikan putus koneksi saat Smart Sync dan pemulihan Push setelah aplikasi ditutup paksa sebagai tes penerimaan FEAT-33.

**Kasus di luar matriks yang perlu diuji** · Repo dengan kepemilikan yang ditolak Git, konflik nama referensi saat fetch, objek Git hilang, perubahan mode executable tanpa perubahan isi, serta file yang disembunyikan oleh `assume-unchanged` atau `skip-worktree`. Belum ada kesimpulan dari audit ini untuk kasus-kasus tersebut.

## Verifikasi

| Pengujian pada macOS | Hasil |
| --- | --- |
| `cargo test --workspace --locked --offline --no-fail-fast` | 562 lulus, 0 gagal, 9 diabaikan. Tes server lokal dan pemantauan folder memerlukan izin di luar sandbox. |
| `cargo test --locked --offline -p gitok-app --test flows -- run` | 348 pemeriksaan GUI lulus, 0 gagal. Tes Trash dan Terminal khusus CI dilewati. |
| [Pemulihan saat Commit](../crates/gitok-app/src/app/flows/recovery.rs) dengan `GITOK_CHECK_RECOVERY=1` pada perintah GUI | 5 pemeriksaan lulus. Draf dipulihkan, perubahan dari luar terlihat, dan commit tidak diulang. |
| [Prasyarat](../crates/gitok-app/tests/flows.rs) dengan `GITOK_CHECK_PREREQUISITES=1` pada perintah GUI | 4 kombinasi Git dan gh lulus. |

Enam percobaan tambahan memakai salinan kode, repo sementara dan remote lokal. Percobaan memanggil fungsi core atau menjalankan `Job::run` dengan kondisi antrean yang dibentuk seperti di aplikasi. Teks dan pilihan tombol pada temuan 6 diperiksa di kode UI. Percobaan ini terpisah dari jumlah tes bawaan di atas. Hasilnya belum diverifikasi di Windows, Linux, versi Git lain atau layanan hosting langsung.
