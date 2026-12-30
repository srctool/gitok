# Keandalan CI

Pada run 52666774731, GitHub mencatat keterbatasan kapasitas macOS ARM64 dan kegagalan alokasi sebelum langkah pertama. Window macOS kehilangan artefak karena App tidak berjalan. Kegagalan tes Wayland dan batas waktu Windows terpisah dan sudah lulus di run 52670382719.

Sebelumnya Core dan App berebut dua runner macOS sekaligus. Sekarang keduanya bergantian dalam satu run, lalu Window menguji artefak Dev. Tetap gunakan macos-15 ARM64 untuk perilaku sistem file, proses, UI dan paket universal. macos-latest dapat berpindah versi, macos-26 memakai kelas ARM64 yang sama dan Intel mengubah arsitektur. Tidak ada jaminan kapasitas. Linux menangani format, skrip dan seleksi PR. PR dokumentasi saja melewati matriks. Main selalu diuji lengkap karena release memeriksa SHA. Cache per job dan OS hanya ditulis dari push CI.

Recover CI infrastructure hanya menangani push main terbaru. Workflow membaca anotasi GitHub tanpa checkout dan meminta rerun job gagal pada run asli setelah 1, 2 dan 4 menit. Kegagalan campuran dengan tes, pembatalan pengguna, PR dan release memerlukan pemeriksaan manusia. Peristiwa yang tidak terkirim, token terbatas dan gangguan GitHub dapat menghentikan pemulihan lebih awal. Periksa anotasi lalu gunakan Re-run failed jobs bila perlu. Jangan menerbitkan ulang release otomatis. Pantau waktu antre sebelum mengganti image.
