# UX-22.01 · Acuan Changes dan diff

31 Desember 2026, Gitok Dev 0.2.4, macOS 27.2.1. Skala GPUI 1×,
sidebar 210 px dan panel file 250 px saat diff terbuka. Proyek sementara
memiliki 40 perubahan. Enter pada a.txt membuka satu hunk dengan tiga
baris dihapus dan 48 ditambahkan.

```sh
GITOK_VISUAL=changes cargo test --locked -p gitok-app --features visual-tests --test flows -- run
```

Bandingkan keluaran di `target/visual/macos/changes` dengan gambar berikut.
Tes menghitung baris file utuh dari tinggi daftar tanpa gulir, di kedua
tampilan. Hitung baris kode penuh dari awal baris merah sampai sebelum
batas bawah diff, tanpa judul hunk. Tinggi baris kode 18 px untuk Default
dan 21 px untuk Large. Abaikan bagian baris terakhir yang terpotong.

| Jendela | Teks | Tema | File | Kode | Tampilan |
| --- | --- | --- | ---: | ---: | --- |
| 800x480 | default | light | 6 | 4 | [Changes](light-default-800x480-changes.png) · [Diff](light-default-800x480-diff.png) |
| 800x480 | default | dark | 6 | 4 | [Changes](dark-default-800x480-changes.png) · [Diff](dark-default-800x480-diff.png) |
| 800x480 | large | light | 5 | 1 | [Changes](light-large-800x480-changes.png) · [Diff](light-large-800x480-diff.png) |
| 800x480 | large | dark | 5 | 1 | [Changes](dark-large-800x480-changes.png) · [Diff](dark-large-800x480-diff.png) |
| 1280x800 | default | light | 20 | 27 | [Changes](light-default-1280x800-changes.png) · [Diff](light-default-1280x800-diff.png) |
| 1280x800 | default | dark | 20 | 27 | [Changes](dark-default-1280x800-changes.png) · [Diff](dark-default-1280x800-diff.png) |
| 1280x800 | large | light | 19 | 22 | [Changes](light-large-1280x800-changes.png) · [Diff](light-large-1280x800-diff.png) |
| 1280x800 | large | dark | 19 | 22 | [Changes](dark-large-1280x800-changes.png) · [Diff](dark-large-1280x800-diff.png) |

## Hasil Changes setelah UX-22.02–04

Uji ulang dengan pengaturan di atas pada 31 Desember 2026. Tabel menghitung
baris utuh saat diff terbuka dan Commit tools tertutup. Kolom kiri setiap
pasangan memakai acuan sebelum perubahan. Hasil kedua tema sama.

| Jendela | Teks | File sebelum → sesudah | Kode sebelum → sesudah | Tinggi area kode sesudah | Contoh sesudah |
| --- | --- | ---: | ---: | ---: | --- |
| 800×480 | Default | 6 → 8 | 4 → 7 | 134 px | [Terang](compact/light-default-800x480-diff.png) · [Gelap](compact/dark-default-800x480-diff.png) |
| 800×480 | Large | 5 → 7 | 1 → 4 | 102 px | [Terang](compact/light-large-800x480-diff.png) · [Gelap](compact/dark-large-800x480-diff.png) |
| 1280×800 | Default | 20 → 20 | 27 → 28 | 515 px | |
| 1280×800 | Large | 19 → 20 | 22 → 23 | 492 px | |

Saat diff tertutup, kapasitas daftar file tetap sama dengan acuan.
Tes membuka diff lewat Enter, mengisi draf, membuka dan menutup Commit tools,
lalu memeriksa draf, pilihan file dan posisi tombol Commit. Di jendela
sempit, tes juga menjalankan Refresh dari menu … dengan keyboard.

## Sidebar

```sh
GITOK_VISUAL=sidebar cargo test --locked -p gitok-app --features visual-tests --test flows -- run
```

Gunakan hasil di `target/visual/macos/sidebar`. Skenario ini memakai jendela
900×540, teks Large, nama repo dan branch panjang dengan karakter Jepang.
Tombol ↑ dan ↓ memindahkan pilihan. Untuk setiap tema tes memeriksa lebar
panel yang dirender dan lebar yang tersimpan dalam pengaturan sementara.

- 158 px, tema gelap · [Sebelum](compact/before-sidebar-dark-158.png) dan [sesudah](compact/after-sidebar-dark-158.png).
- 380 px, tema terang · [Sebelum](compact/before-sidebar-light-380.png) dan [sesudah](compact/after-sidebar-light-380.png). Tombol Publish dan pratinjau tetap di dalam jendela. Arahkan penunjuk ke tombol untuk membaca tujuan panjang.

## History

```sh
GITOK_VISUAL=history cargo test --locked -p gitok-app --features visual-tests --test flows -- run
```

Pada 31 Desember 2026, repo uji memiliki 34 commit termasuk 32 commit
tambahan dan branch kedua dengan nama panjang. Tes menghitung commit utuh
tanpa baris tanggal. Di 800×480, teks Large naik dari 10 ke 11 commit
dan Default tetap 11. Di 1280×800 kedua ukuran teks tetap 23. Nama repo
dan branch terbaca setelah Push beserta pratinjaunya pindah ke footer.
Tes memilih a.txt melalui File history dengan keyboard dan kembali dengan Esc.

- Terang, 800×480 Large · [Sebelum](history/before-light.png) dan [sesudah](history/after-light.png).
- Gelap, 800×480 Large · [Sebelum](history/before-dark.png) dan [sesudah](history/after-dark.png).

## Settings

```sh
GITOK_VISUAL=settings cargo test --locked -p gitok-app --features visual-tests --test flows -- run
GITOK_CHECK_COMBOBOX=1 cargo test --locked -p gitok-app --features visual-tests --test flows -- run
```

Lebar sidebar dan ukuran teks mengikuti skenario Changes. Jalur Git pada
gambar disetel ke `/usr/bin/git` untuk menyembunyikan direktori sementara.
Di 800×480 dengan teks Large, empat pengaturan pertama kini terlihat
lengkap sampai keterangan When pulling. Sebelumnya keterangan itu berada
di luar layar. Pilih Start with dengan ↑/↓ dan Enter, periksa pengaturan
yang tersimpan, lalu kembali ke repo dengan Esc. Skenario combobox
memeriksa pilihan saat Settings dibuka kembali.

- Terang, 800×480 Large · [Sebelum](settings/before-light.png) dan [sesudah](settings/after-light.png).
- Gelap, 800×480 Large · [Sebelum](settings/before-dark.png) dan [sesudah](settings/after-dark.png).

## Tinggi tombol dan menu

31 Desember 2026, Gitok Dev 0.2.4 pada macOS 27.2.1. Pada jendela 800 × 480,
tombol menu **…** dan **Diff Theme** sebelumnya memakai tinggi bawaan GPUI.
Keduanya kini memakai tinggi satu baris tombol ringkas Gitok beserta padding
dan cincin fokus. Ukuran berikut diambil dari bingkai kontrol AppKit pada 2×.

| Ukuran teks | Menu sebelumnya (pt) | Tombol dan menu sekarang (pt) |
| --- | ---: | ---: |
| Small | 24 | 22 |
| Default | 28 | 24,5 |
| Large | 32 | 27,5 |

[Skenario aksesibilitas](../../../crates/gitok-app/tests/visual/README.md#aksesibilitas)
membandingkan tinggi Fetch dengan delapan kontrol lain pada skala GPUI 100%,
125%, 150% dan 200% untuk ketiga ukuran teks. Hasil visual berikut memakai
skala 100% dan repo uji yang sama dengan tabel Changes.

- Default, terang · [Sebelum](compact/light-default-800x480-diff.png) dan [sesudah](toolbar/light-default-800x480-diff.png).
- Large, gelap · [Sebelum](compact/dark-large-800x480-diff.png) dan [sesudah](toolbar/dark-large-800x480-diff.png).
