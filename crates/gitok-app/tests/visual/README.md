# Regresi visual Gitok Dev

Jalankan dari root proyek pada sesi desktop aktif. [Referensi macOS](macos/) dibuat di macOS 27.2.1 dengan Gitok Dev 0.2.1 dan jendela 900 × 540 piksel logis pada layar Retina 2×. GPUI perlu menyediakan permukaan render minimal 1.800 × 1.080 piksel fisik. Gunakan lingkungan dan font yang sama agar rasterisasi teks konsisten.

```sh
GITOK_VISUAL=check cargo test --locked -p gitok-app --features visual-tests --test flows -- run
```

Program tes membuka proyek sementara, lalu menampilkan tiga keadaan terkontrol. Pengaturan, daftar proyek, dan status Git berasal dari lingkungan tes.

| Nama | Tampilan |
| --- | --- |
| empty | Home tanpa riwayat proyek |
| loading | Proyek sedang dibaca melewati ambang tampil indikator |
| failed | Home dengan panduan saat Git tidak ditemukan |

Setiap keadaan digambar dengan tema Light dan Dark pada skala GPUI 1× dan 2×. Tes mengambil hasil render GPUI tanpa isi desktop atau dekorasi jendela dari OS. Skala 1× memakai area 900 × 540 dari permukaan render, sedangkan 2× memakai 1.800 × 1.080. Kedua skala dirender secara terpisah.

Perbedaan dimensi, satu kanal RGBA yang berubah, atau referensi yang hilang menyebabkan tes gagal. Untuk setiap kegagalan, periksa gambar aktual di `target/visual/<os>/` dan pesan di terminal. Untuk perubahan piksel, pesan mencantumkan jumlah piksel berbeda dan koordinat pertama dari pojok kiri atas. Hasil lama bisa tetap berada di folder tersebut.

## Memperbarui referensi

Mode berikut menulis ulang 12 PNG dalam `crates/gitok-app/tests/visual/<os>/`. Pakai ketika tampilan sengaja diubah atau saat menyiapkan referensi untuk OS baru. Versi aplikasi di sidebar juga ikut dibandingkan.

```sh
GITOK_VISUAL=record cargo test --locked -p gitok-app --features visual-tests --test flows -- run
```

Tinjau gambar yang berubah, lalu jalankan `check` kembali. Fitur ini hanya dipakai dalam pengujian Gitok Dev. Dukungan pengambilan gambar dan referensi untuk Windows serta Linux belum diverifikasi.
