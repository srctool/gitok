# Daftar masalah Gitok

## Rilis Linux

- [x] `ISSUE-01` Perbaiki kegagalan `./scripts/package-linux.sh` di GitHub Actions (`Permission denied`, kode keluar `126`).

  Pada runner `ubuntu-24.04`, langkah [Linux → Package](.github/workflows/release.yml#L203) menjalankan [skrip pengemasan](scripts/package-linux.sh) secara langsung. Saat gagal, Git mencatat skrip dengan mode `100644` tanpa izin eksekusi. Proses berhenti sebelum pembuatan paket dimulai.

  **Selesai 30 Desember 2026**. Pada revisi `3c1bf60`, Git mencatat mode `100755`. [Job Linux v0.2.2](https://github.com/srctool/gitok/actions/runs/52682104652/job/163060391375) di Ubuntu 24.04 berhasil mengemas dan mengunggah tar.gz, AppImage, deb, rpm dan Flatpak sebagai [artefak release-linux](https://github.com/srctool/gitok/actions/runs/52682104652/artifacts/18212721639). Publikasi rilis dilewati karena [penandatanganan macOS gagal](https://github.com/srctool/gitok/actions/runs/52682104652/job/163060389679). Tindak lanjut ada di [REL-02](NEXT.md#persiapan-rilis-stabil-v100).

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

## CI macOS

- [x] `ISSUE-02` Perbaiki kegagalan unduhan artefak `gitok-macos-15` pada job `Window (macOS)`.

  Pada [run 52137867797](https://github.com/srctool/gitok/actions/runs/52137867797), [langkah unduhan](.github/workflows/ci.yml#L129-L132) tidak menemukan artefak `gitok-macos-15`. Job berhenti sebelum pengujian jendela dan alur aplikasi dimulai.

  **Pemeriksaan 29 Desember 2026**. GitHub Actions mencatat status `cancelled` tanpa daftar langkah untuk job `App (macos-15)` pada [run 52137867797](https://github.com/srctool/gitok/actions/runs/52137867797/job/161219649871) dan [run 52318364700](https://github.com/srctool/gitok/actions/runs/52318364700/job/161806421242). Tidak ada catatan bahwa langkah Build atau unggahan artefak berjalan di kedua job tersebut. Penyebab pembatalan belum diketahui. Periksa status runner dan job pembuat artefak sebelum mengubah langkah unduhan.

  **Terverifikasi pada `e561fa8`**. [App (macos-15)](https://github.com/srctool/gitok/actions/runs/52463844643/job/162299020109) dan [Window (macOS)](https://github.com/srctool/gitok/actions/runs/52463844643/job/162301533007) berhasil. Job Window mengunduh artefak dan menuntaskan pengujian jendela. Penyebab pembatalan sebelumnya belum diketahui.

  **Log GitHub Actions**

  ```text
  Run actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333
    with:
      name: gitok-macos-15
      path: program
      merge-multiple: false
      repository: srctool/gitok
      run-id: 52137867797
      skip-decompress: false
      digest-mismatch: error
    env:
      RUSTUP_TOOLCHAIN: 1.101.0
      CARGO_INCREMENTAL: 0
      CARGO_TERM_COLOR: always
  Downloading single artifact
  Error: Unable to download artifact(s): Artifact not found for name: gitok-macos-15
          Please ensure that your artifact is not expired and the artifact was uploaded using a compatible version of toolkit/upload-artifact.
          For more information, visit the GitHub Artifacts FAQ: https://github.com/actions/toolkit/blob/main/packages/artifact/docs/faq.md
  ```
