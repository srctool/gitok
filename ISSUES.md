# Daftar masalah Gitok

## Rilis Linux

- [ ] `ISSUE-01` Perbaiki kegagalan `./scripts/package-linux.sh` di GitHub Actions (`Permission denied`, kode keluar `126`).

  Pada runner `ubuntu-24.04`, langkah [Linux → Package](.github/workflows/release.yml#L203) menjalankan [skrip pengemasan](scripts/package-linux.sh) secara langsung. Saat gagal, Git mencatat skrip dengan mode `100644` tanpa izin eksekusi. Proses berhenti sebelum pembuatan paket dimulai.

  **Checkpoint 27 Desember 2026**. Mode skrip diubah menjadi `100755` tanpa mengubah isi. Pemeriksaan `sh -n` lulus. Checkout bersih dari patch di repo sementara mempertahankan izin eksekusi. Di macOS, skrip berjalan sampai pemeriksaan OS dan keluar dengan kode `1` sesuai rancangan. Verifikasi Ubuntu masih menunggu revisi yang memuat perbaikan ini.

  **Verifikasi perbaikan** dengan menjalankan ulang job Linux dari checkout bersih. Pastikan langkah **Package** berhasil dan kelima paket terunggah sebagai artefak `release-linux`.

  **Log GitHub Actions**

  ```text
  Run ./scripts/package-linux.sh
    ./scripts/package-linux.sh
    shell: /usr/bin/bash --noprofile --norc -e -o pipefail {0}
    env:
      RUSTUP_TOOLCHAIN: 1.101.0
      CARGO_INCREMENTAL: 0
      CARGO_TERM_COLOR: always
      GH_TOKEN: ***
      CACHE_ON_FAILURE: false
  /home/runner/work/_temp/20461c45-47b9-4bad-ba1b-640e3fbbcddb.sh: line 1: ./scripts/package-linux.sh: Permission denied
  Error: Process completed with exit code 126.
  ```
