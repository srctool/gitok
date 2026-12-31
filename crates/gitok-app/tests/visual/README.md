# Regresi visual Gitok Dev

Jalankan dari root proyek pada sesi desktop aktif. [Referensi macOS](macos/) dibuat di macOS 27.2.1 dengan Gitok Dev 0.2.4 dan jendela 900 × 540 piksel logis pada layar Retina 2×. GPUI perlu menyediakan permukaan render minimal 1.800 × 1.080 piksel fisik. Gunakan lingkungan dan font yang sama agar rasterisasi teks konsisten.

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

## Aksesibilitas

[Jalankan skenario UX-17](../../src/app/flows/visual/accessibility.rs) dari akar proyek dengan sesi desktop aktif. Tes membuka Gitok Dev pada 800 × 480 dan memakai repo sementara serta remote lokal. Mode ini tidak membaca atau memperbarui PNG.

```sh
GITOK_VISUAL=accessibility cargo test --locked -p gitok-app --features visual-tests --test flows -- run
```

Di macOS, tes meminta pohon aksesibilitas dari jendela Gitok Dev sendiri tanpa mengubah pengaturan VoiceOver. Tes memeriksa nama dan status kontrol di GPUI, berpindah repo dengan panah, membuka History melalui `AXPress`, lalu memeriksa tab dan repo yang dipilih melalui AppKit. Fetch ke remote lokal yang tidak ada memicu status dan pesan gagal. Tes memeriksa teks pengumuman melalui nilai AccessKit dan `AXValue` AppKit sambil memastikan fokus tetap pada repo. Tes menelusuri urutan Tab, membuka dan menutup detail dengan Enter, lalu memulihkan remote dan memeriksa pesan sukses. Status operasi massal hanya diumumkan dari sidebar. Waktu yang berubah setiap detik tetap terlihat di layar tanpa mengulang pengumuman.

Di Windows dan Linux, aktifkan pembaca layar sebelum menjalankan skenario. Tes memerlukan pohon aksesibilitas GPUI yang aktif. Jika pohon tidak tersedia, catat OS, sesi desktop, dan pesan kegagalan. Kedua platform masih perlu diverifikasi. Di PowerShell gunakan perintah berikut.

```powershell
$env:GITOK_VISUAL = 'accessibility'
try {
    cargo test --locked -p gitok-app --features visual-tests --test flows -- run
} finally {
    Remove-Item Env:GITOK_VISUAL
}
```

### Verifikasi suara

Ulangi secara manual dengan VoiceOver di macOS, Narrator di Windows, dan Orca di Linux. Gunakan proyek uji berisi submodule dan satu file yang berubah. Siapkan remote lokal khusus pengujian dan pindahkan sementara folder remote itu sebelum Fetch. Kembalikan folder sesudahnya.

| Tindakan | Yang perlu didengar |
| --- | --- |
| Pindahkan fokus ke sidebar, lalu tekan panah bawah dan atas | Nama repo, branch, jumlah perubahan, serta repo terpilih mengikuti fokus. |
| Telusuri tombol Fetch dan Pull, lalu buka History dan kembali ke Changes | Pratinjau menyebut arah dan jumlah commit. Tab aktif disebutkan saat berganti. |
| Buka diff dan gunakan Commit tools | Nama tombol dan keadaan terbuka atau tertutup sesuai dengan panel. |
| Jalankan Fetch ke remote uji yang tidak tersedia | Ketika operasi cukup lama, status terdengar selama Fetch. Ketika gagal, pesan menyebut repo dan masalah tanpa memindahkan fokus. |
| Tekan Tab hingga Show details, lalu Enter dua kali | Detail muncul lalu tertutup. Fokus tetap pada tombol dan status lama tidak terbaca lagi. |

Catat versi Gitok, OS dan pembaca layar, tindakan, ucapan aktual, serta perbedaannya di [UX-17](../../../../NEXT.md#interaksi-harian). Keberhasilan tes otomatis tidak menjamin pengumuman suara terdengar.

## Skala dan jendela

Untuk [REF-P2.01](../../../../NEXT.md#ref-p2-rapikan-ui-dan-batas-akses), buka sesi desktop dan jalankan dari akar proyek.

```sh
GITOK_VISUAL=scale cargo test --locked -p gitok-app --features visual-tests --test flows -- run
```

[Skenario skala](../../src/app/flows/visual/scale.rs) mengubah skala GPUI di jendela 900 × 540 dengan teks Large. Urutannya 100%, 125%, 150%, 200%, lalu kembali ke 100%. Pengaturan layar OS tetap sama. Tes memeriksa fokus, draf, glyph Latin beraksen, Jepang, Arab dan emoji, klik Commit tools, pilihan tab dan perpindahan repo dengan panah. Font untuk keempat sampel harus tersedia. Pembulatan batas panel saat render boleh berbeda hingga satu piksel fisik. Nilai yang disimpan harus tetap 225 dan 265 piksel logis. Di macOS dengan layar 2×, periksa juga hasil render di `target/visual/macos/scale/`.

Pada macOS, tes ini juga memindahkan jendela Gitok Dev lalu mengembalikannya dan memastikan tombol tutup, perkecil serta perbesar terlihat dan aktif. Untuk menjalankan [uji dialog AppKit](../../src/app/flows/visual/folder.rs) gunakan perintah berikut.

```sh
GITOK_VISUAL=folder cargo test --locked -p gitok-app --features visual-tests --test flows -- run
```

Tes membatalkan **File → Open Folder…** dan dialog penggantian repo. Keduanya hanya boleh menerima folder. Hanya dialog pertama boleh memilih lebih dari satu folder. Sesudah pembatalan, tombol panah harus tetap bekerja dan draf repo harus utuh.

Pada Windows dan Linux, ulangi pada skala layar yang tersedia, termasuk perpindahan antarlayar. Seret judul jendela, perkecil, pulihkan, perbesar, lalu periksa klik pada tab dan panel. Buka dialog dengan Ctrl+O, batalkan, lalu coba buka folder uji bernama Unicode. Catat OS, sesi desktop, skala, font yang terpasang dan hasil interaksi asli secara terpisah dari simulasi GPUI.
