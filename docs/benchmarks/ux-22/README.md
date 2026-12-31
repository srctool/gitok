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
