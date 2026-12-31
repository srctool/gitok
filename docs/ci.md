# Keandalan CI

Pada run 52666774731, GitHub mencatat keterbatasan kapasitas macOS ARM64 dan kegagalan alokasi sebelum langkah pertama. Window macOS kehilangan artefak karena App tidak berjalan. Kegagalan tes Wayland dan batas waktu Windows terpisah dan sudah lulus di run 52670382719.

## Satu runner macOS per putaran

Pada [percobaan ketiga CI 3640223](https://github.com/srctool/gitok/actions/runs/52709166277/attempts/3), GitHub membatalkan App sebelum langkah pertama karena runner tidak tersedia. Window macOS kemudian gagal mengunduh artefak. Core macOS dan semua pengujian Windows dan Linux lulus. Menjalankan Core dan App secara bergantian masih membutuhkan tiga alokasi Mac, termasuk Window.

Sekarang satu job **App + Core + Window (macos-15)** menjalankan ketiga kelompok pada satu mesin dan satu cache Cargo. Build tetap mengunggah artefak Dev. [Tes jendela](../scripts/ci-window.sh) langsung memakai hasil build yang sama. Core tetap memeriksa Git bawaan dan Git 2.38.0 jika App gagal. Kegagalan tetap menggagalkan CI. Jika perlu mengulang job, ketiga kelompok akan dijalankan kembali.

Pada 30 Desember 2026, [CI c46497f](https://github.com/srctool/gitok/actions/runs/52727931016) lulus sembilan job pada percobaan pertama. [Job gabungan](https://github.com/srctool/gitok/actions/runs/52727931016/job/163189922516) mengunggah artefak Dev dan menyelesaikan tes GUI serta Core pada runner yang sama. Gunakan [pemeriksaan sebelum tag](rilis.md#pemeriksaan-sebelum-membuat-tag) untuk memeriksa CI pada commit yang akan dirilis.

GitHub mencantumkan [macos-15 dan macos-26](https://docs.github.com/en/actions/reference/runners/github-hosted-runners) sebagai runner ARM64. Label tetap menjaga versi OS saat label latest berpindah. Ketersediaan runner tetap bergantung pada GitHub. Jika menerapkan aturan branch baru, gunakan nama job gabungan untuk pemeriksaan wajib Mac.

Ubuntu menangani format, skrip dan seleksi PR. Windows dan Linux tetap menguji Core dan App secara terpisah. Window mengunduh artefak Windows dan Linux untuk menguji Windows, X11 dan Wayland. PR dokumentasi saja melewati matriks. Main selalu diuji lengkap karena rilis memeriksa SHA. Hanya push CI yang menulis cache.

## Pemulihan gangguan runner

[Recover CI infrastructure](../.github/workflows/recover-ci.yml) menangani CI pada SHA terbaru di `main` dari push maupun `workflow_dispatch` setelah sinkronisasi versi. GitHub dapat mencatat job yang gagal mendapat runner sebagai `cancelled`. Semua job yang gagal atau dibatalkan harus belum menjalankan langkah apa pun dan setiap anotasi kegagalan harus menunjukkan gangguan layanan yang dikenal. Tanpa bukti itu, termasuk jika pengguna membatalkan CI, workflow berhenti. Job ini tidak melakukan checkout atau membaca artefak.

Setelah jeda 1, 2 atau 4 menit, workflow memeriksa kembali nomor percobaan, status dan SHA main sebelum meminta pengulangan job gagal. Maksimum tiga percobaan tambahan per run. Kegagalan campuran dengan tes, PR dan rilis perlu pemeriksaan manusia. Periksa anotasi jika webhook tidak terkirim, token terbatas atau kapasitas GitHub belum pulih. Jangan menerbitkan ulang rilis otomatis.
