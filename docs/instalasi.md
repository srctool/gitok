# Menyiapkan Gitok

Ikuti [petunjuk menjalankan Gitok](../README.md#menjalankan-dari-kode-sumber)
untuk build lokal. Untuk aplikasi yang sudah terpasang, periksa kebutuhan
sesuai fitur yang Anda pakai.

| Fitur | Prasyarat |
| --- | --- |
| Buka repo, clone, initialize, diff, stage, commit dan branch | Git CLI 2.38 atau lebih baru. |
| Fetch, Pull, Push, Sync dan push ke fork | Git CLI dan akses ke remote terkait melalui SSH atau HTTPS. |
| Pilih sumber Issues, PR atau MR | Git CLI untuk membaca daftar remote. |
| Baca Issues, MR, diff dan status pipeline GitLab | GitLab CLI (`glab`) dengan akun yang dapat membaca proyek. |
| Baca Issues, PR, diff PR dan Merge Queue di Gitok | GitHub CLI (`gh`) dengan akun GitHub.com yang punya izin baca. |
| Buka repo atau PR di GitHub | Browser. GitHub dapat meminta Anda masuk di browser. |
| Auto Commit dengan AI, Code review dan Agent task | CLI Claude, OpenCode atau Hermes yang sudah Anda siapkan. Auto Commit lokal tetap tersedia tanpa agent. |

## Git

Pasang Git sesuai sistem Anda melalui panduan untuk
[macOS](https://git-scm.com/install/mac),
[Windows](https://git-scm.com/install/windows) atau
[Linux](https://git-scm.com/install/linux). Periksa dengan `git --version`.

Gitok memerlukan **Git 2.38 atau lebih baru** untuk memeriksa hasil merge
tanpa mengubah index dan folder kerja. Jika Git yang terdeteksi terlalu lama,
perbarui Git atau pilih versi yang lebih baru di **Settings → Git**.
Gunakan rilis terkini yang didukung sistem Anda.

Saat membuka Gitok, tunggu pemeriksaan Git selesai. Jika program tidak
ditemukan, pilih **Choose Git…** dan pilih berkas program tepercaya.
Tombol **Git settings** di pesan membuka Settings dengan bagian Git di
atas agar Anda bisa memeriksa pilihan program tanpa membuka dialog berkas.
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

## Agent AI opsional

Pasang CLI dari sumber resmi penyedia dan siapkan akun serta model di
terminal. Jalankan `claude --help`, `opencode --help` atau `hermes --help`
sesuai pilihan Anda. Di **Settings → Agent**, pilih agent tersebut.
Gitok menjalankan `--help` di folder kosong sebelum menyimpan pilihan
dan sebelum setiap permintaan. Pemeriksaan ini tidak menguji login.

Jika pemeriksaan gagal, pilihan sebelumnya tetap aktif.

- Setelah memasang program di folder yang sudah ada di PATH, tekan
  **Check again**. Jika berhasil, Gitok mengaktifkan agent itu.
- Jika PATH berbeda dari terminal, tekan **Choose program…** dan pilih
  berkas program tepercaya. Untuk kembali mencari lewat PATH, pilih
  **Use PATH**. Keduanya memeriksa lokasi tanpa mengganti agent aktif.
  Pilih lagi nama agent untuk mengaktifkannya.
- Pilih **No AI** untuk memakai pesan lokal. Commit manual tetap tersedia.

### Data yang diteruskan ke agent

Gitok menjalankan CLI pilihan Anda dalam folder sementara dan meneruskan
permintaan lewat input standar. CLI dapat menghubungi penyedia model sesuai
konfigurasinya. Periksa pengaturan penyimpanan data penyedia sebelum
memakai kode privat. Folder sementara tidak membatasi seluruh akses CLI.

| Aksi | Isi permintaan |
| --- | --- |
| Auto Commit dengan **No AI** | Gitok menyusun pesan lokal dari jenis perubahan dan nama file tanpa meminta pesan dari agent. |
| Auto Commit dengan AI | Bahasa, gaya, instruksi khusus, daftar hingga 300 perubahan dan cuplikan diff. Batas potongan isi sekitar 8 KiB per file dan 64 KiB keseluruhan. |
| Code review | Perubahan teks beserta lokasi baris, maksimal 100 perubahan dengan batas masukan diff 64 KiB. |
| Agent task | Instruksi, path dan seluruh isi file teks yang dipilih di worktree, maksimal 64 KiB untuk file. |
| Penulisan ulang laporan harian | Seluruh draf yang dikirim untuk ditulis ulang. Draf awal dapat memuat nama repo, branch, judul commit dan jumlah perubahan lokal. |

Auto Commit dan Code review memakai perubahan staged jika ada. Jika tidak
ada yang staged, keduanya memakai perubahan file terlacak di luar submodule.
Untuk membatasi cakupan, stage hanya bagian yang boleh dikirim dan periksa
diff staged, termasuk nama file, baris yang dihapus dan konteks di sekitarnya.
Mengosongkan staging bisa memperluas cakupan. Bila ada rahasia di dalam
cakupan, gunakan pesan lokal dan hindari mengirim konten itu ke agent.

### Mengecualikan file dari permintaan AI

Auto Commit dengan AI, Code review dan Agent task membatalkan seluruh
permintaan bila ada file yang dilindungi dalam cakupannya. Gitok memeriksa
nama lama dan baru saat file dipindahkan. Nama bawaan mencakup `.env`,
`.env.*`, `.netrc`, `.npmrc`, `.pypirc`, `.git-credentials`, `.ssh`, `.aws`,
`id_rsa`, `id_ed25519`, `id_ecdsa`, `id_dsa`, `credentials.json`,
`secrets.json` dan ekstensi `.key`, `.pem`, `.p12`, `.pfx`. Pemeriksaan
nama bawaan mengabaikan perbedaan huruf besar dan kecil.

Tambahkan pola lokal ke berkas yang ditunjukkan oleh
`git rev-parse --git-path info/attributes`. Untuk berbagi aturan dengan
tim, gunakan `.gitattributes` di repo. Contoh berikut melindungi seluruh
isi folder private di akar repo dan semua file berekstensi .vault.

```gitattributes
private/** gitok-sensitive
*.vault gitok-sensitive
```

Periksa aturan Git dengan `git check-attr gitok-sensitive -- private/data.txt`.
Nilai `set` berarti file dilindungi. Aturan bawaan tetap berlaku walaupun
atribut tidak disetel. Gitok memeriksa nama file, sehingga rahasia dalam
file lain, judul commit, draf laporan dan instruksi yang diketik sendiri
tetap perlu Anda periksa. Jika proses agent gagal, Gitok menampilkan
status keluar dan menyembunyikan keluaran yang mungkin mengulang diff.

Saat membuat pesan **No AI**, Gitok memblokir transport Git dan pengambilan
otomatis objek dari remote. Jika objek belum tersedia di partial clone,
operasi bisa gagal. Pembatasan ini hanya berlaku untuk perintah Git yang
menyusun pesan. Program eksternal seperti filter yang dikonfigurasi sendiri
di repo tetap mengikuti pengaturan Anda.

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

## GitLab CLI opsional

[Pasang GitLab CLI](https://docs.gitlab.com/cli/) dan masuk ke host yang
tercantum di URL fetch. Untuk GitLab.com, gunakan `gitlab.com`. Untuk
`git@code.example.org:group/subgroup/app.git`, jalankan perintah berikut.

```sh
glab auth login --hostname code.example.org --use-keyring
```

Untuk URL seperti `https://code.example.org:8443/group/app.git`, sertakan
port pada alamat API. Gitok memeriksa `api_host` sebelum meminta data.

```sh
glab auth login --hostname code.example.org --api-host code.example.org:8443 --api-protocol https --use-keyring
```

Port SSH hanya dipakai Git. Gitok membuka tautan browser melalui HTTPS.
Di **Remotes**, pilih **Use as GitLab…** untuk server sendiri dan periksa
alamat yang muncul. Di GitLab.com, pilih **Use for Issues & MRs** langsung.
Buka **GitLab · Issues & MRs**. Jika perlu, pilih **Choose glab…** atau
**Copy sign-in command**, lalu **Check again**. Gitok menyimpan lokasi
`glab` terpisah dari `gh`. Kredensial tetap dikelola oleh CLI.

## Update dan rollback

Pada instalasi yang dikenali, klik **Update** di sidebar dan konfirmasikan
restart. Gitok memerlukan koneksi ke GitHub dan akses tulis ke folder
aplikasi. Selesaikan operasi yang aktif dan simpan draf commit lebih dulu.
Gitok memeriksa ulang rilis setelah konfirmasi. Jika paket berubah,
Gitok membatalkan unduhan dan memperbarui penanda. Periksa versi lalu
klik **Update** lagi untuk menyetujui paket baru. Jika paket ditarik,
penanda menghilang dan Gitok memeriksa lagi setelah sepuluh menit.

Gitok mengunduh paket ke folder sementara di samping aplikasi, memeriksa
ukuran, SHA-256, format executable dan versi production, lalu membuka versi
baru. Draf yang belum disimpan menghalangi pemasangan. Jika penggantian
gagal atau jendela baru tidak terbuka, Gitok mencoba mengembalikan berkas
lama dan menampilkan alasan kegagalan.

Gitok memakai curl sistem dan metadata [rilis GitHub](https://github.com/srctool/gitok/releases).
Pemeriksaan SHA-256 membandingkan unduhan dengan catatan GitHub untuk aset
yang sama. Keasliannya tetap bergantung pada GitHub dan akun penerbit.
Periksa juga [batas penandatanganan paket](rilis.md).

Pembaruan langsung mendukung Gitok.app universal, ZIP Windows x64 biasa
dan portable, arsip Linux x86_64 lengkap serta AppImage. Pertahankan
berkas lisensi di samping executable saat mengekstrak ZIP atau tar.gz.
Untuk instalasi terkelola, gunakan pengelola paket semula. Penanda
**Update available** membuka halaman rilis untuk pemasangan manual.
Gitok Dev memakai konfigurasi terpisah dan diperbarui dari kode sumber.

### Pemulihan manual

Pilih versi stabil dan format yang sama dengan instalasi saat ini.

| Instalasi | Paket | Folder konfigurasi Gitok |
| --- | --- | --- |
| macOS Apple silicon atau Intel | macos-universal.zip untuk updater, DMG atau .dmg.zip untuk Finder | `~/Library/Application Support/local.gitok` |
| Windows x64 | windows-x64.zip atau setup.exe | `%APPDATA%\Gitok` |
| Windows portable x64 | windows-x64-portable.zip | `data` di samping Gitok.exe |
| Linux x86_64 | tar.gz, AppImage, DEB amd64 atau RPM x86_64 | `$XDG_CONFIG_HOME/gitok` atau `~/.config/gitok` |
| Linux Flatpak | linux-x86_64.flatpak | `~/.var/app/io.github.srctool.Gitok/config/gitok` secara default |

1. Tutup Gitok. Salin seluruh folder konfigurasi ke lokasi terpisah.
   Simpan paket versi lama sampai versi baru berhasil digunakan.
2. Unduh paket baru ke folder lain. Bila unduhan terputus, biarkan aplikasi
   lama di tempatnya. Unduh ulang sebelum mencoba ekstraksi.
3. Untuk arsip, ekstrak ke folder kosong. Periksa nama dan versi lewat
   `--version` pada executable dari sumber tepercaya. Hasil production
   berbentuk `Gitok X.Y.Z (local.gitok)`. Di macOS executable berada di
   `Gitok.app/Contents/MacOS/gitok`. Pada Windows portable, pastikan berkas
   `portable` ada dan salin cadangan `data` ke folder baru.
4. Pindahkan aplikasi lama ke lokasi cadangan sebelum menempatkan pengganti.
   Untuk installer dan manajer paket, gunakan metode pemasangan semula.
   Hindari opsi penghapusan data pengguna.
5. Jika pemasangan gagal, kembalikan aplikasi lama atau pasang kembali
   paket versi sebelumnya. Bila versi baru sempat mengubah pengaturan,
   tutup aplikasi, simpan folder konfigurasi yang berubah secara terpisah,
   dan pulihkan salinan langkah pertama. Periksa proyek dan pengaturan
   setelah membuka versi lama.
