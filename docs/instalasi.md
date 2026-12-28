# Menyiapkan Gitok

Ikuti [petunjuk menjalankan Gitok](../README.md#menjalankan-dari-kode-sumber)
untuk build lokal. Untuk aplikasi yang sudah terpasang, periksa kebutuhan
sesuai fitur yang Anda pakai.

| Fitur | Prasyarat |
| --- | --- |
| Buka repo, clone, initialize, diff, stage, commit dan branch | Git CLI. Git 2.23 atau lebih baru untuk perintah switch. |
| Fetch, Pull, Push, Sync dan push ke fork | Git CLI dan akses ke remote terkait melalui SSH atau HTTPS. |
| Pilih sumber Issues dan PR | Git CLI untuk membaca daftar remote. Tidak perlu login GitHub. |
| Baca Issues, PR, diff PR dan Merge Queue di Gitok | GitHub CLI (`gh`) dengan akun GitHub.com yang punya izin baca. |
| Buka repo atau PR di GitHub | Browser. GitHub dapat meminta Anda masuk di browser. |

## Git

Pasang Git sesuai sistem Anda melalui panduan untuk
[macOS](https://git-scm.com/install/mac),
[Windows](https://git-scm.com/install/windows) atau
[Linux](https://git-scm.com/install/linux). Periksa dengan `git --version`.

Saat membuka Gitok, tunggu pemeriksaan Git selesai. Jika program tidak
ditemukan, pilih **Choose Git…** dan pilih berkas program tepercaya.
Gunakan **Use PATH** untuk melepas pilihan tersimpan. Setelah memasang
Git, klik **Check again**. Jika peluncur desktop belum menerima PATH baru,
pilih langsung berkas program. Lihat versi dan lokasi di **Settings → Git**.

Jika Git hilang di tengah operasi, periksa **History**, file yang
di-stage, dan status remote setelah terhubung kembali. Gitok membaca
ulang repo tanpa menjalankan ulang operasi tulis. Periksa hasilnya
sebelum memutuskan untuk mencoba lagi.
Setelah memilih **Use PATH** atau **Choose Git…**, tutup Settings untuk
kembali ke pesan operasi. **Check remote** membaca branch tujuan Push
yang digunakan saat pengiriman. Untuk Push All, buka kembali proyek asal
dan periksa repo yang gagal. Jika Git terlalu lama untuk membaca alamat Push terpisah
atau server belum dapat dihubungi, periksa branch secara manual.
Lihat [Push ke fork atau branch lain](../README.md#push-ke-fork-atau-branch-lain).

## GitHub CLI opsional

[Pasang GitHub CLI](https://cli.github.com/) jika ingin memakai panel
GitHub. Di terminal, masuk ke akun yang berhak membaca repo tersebut.

```sh
gh auth login --hostname github.com --web
```

Saat panel meminta login, **Copy sign-in command** menyalin perintah
di atas. Selesaikan proses di terminal dan browser, lalu klik **Check again**.
Jika Gitok tidak menemukan program, gunakan **Choose gh…** untuk memilih
program tepercaya. Jika akses ditolak, cocokkan akun dengan sumber
`owner/repo` di dialog. Periksa juga izin organisasi untuk repo privat.
Jika Anda hanya perlu membuka repo, gunakan **Open on GitHub**.

Gitok tidak meminta token untuk operasi Git lokal. Bila Anda sendiri
mengonfigurasi `gh` sebagai credential helper Git, Git dapat memanggilnya
untuk autentikasi HTTPS. Lihat [panduan panel GitHub](../README.md#issues-dan-pull-request-github).
