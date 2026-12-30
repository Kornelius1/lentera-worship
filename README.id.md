<p align="center">
  <img src="docs/images/logo.png" alt="Logo Lentera Worship" width="120">
</p>

<h1 align="center">Lentera Worship</h1>

<p align="center">
  <a href="README.md">English</a> | Bahasa Indonesia
</p>

<p align="center">
  Perangkat lunak presentasi untuk lirik lagu, ayat Alkitab, dan slide ibadah.<br>
  Gratis untuk penggunaan nonkomersial. Kode sumber tersedia.
</p>

<p align="center">
  <a href="https://github.com/Kornelius1/lentera-worship/releases/latest">
    <img src="docs/images/download-button-en.svg" alt="Unduh Lentera Worship untuk Windows" width="300">
  </a>
</p>
<p align="center">
  <img src="https://img.shields.io/github/downloads/Kornelius1/lentera-worship/total?style=flat&label=downloads&labelColor=0A1F3D&color=EA2227" alt="Total unduhan">
  <img src="https://img.shields.io/github/v/release/Kornelius1/lentera-worship?style=flat&label=release&labelColor=0A1F3D&color=F0BE5F" alt="Rilis terbaru">
  <img src="https://img.shields.io/badge/license-PolyForm%20Strict-EA2227?style=flat&labelColor=0A1F3D" alt="Lisensi">
</p>

https://github.com/user-attachments/assets/71da713c-bd73-4080-beab-ed725771b907

## Fitur

- **Lirik lagu**: menampilkan lirik lagu slide demi slide
- **Ayat Alkitab**: menampilkan firman Tuhan selama ibadah
- **Tampilan proyektor**: layar output yang bersih untuk proyektor
- **Editor**: props, pesan, garis panduan, salin dan tempel gaya, serta dukungan alpha untuk media
- **Ekspor dan simpan**: simpan atau buka sesi beserta props dan pesan, dan ekspor kombinasi slide, props, dan pesan sesuai kebutuhan
- **Layar dan timer panggung**: pilih layar output dan tampilkan timer hitung mundur untuk panggung
- **Remote web**: kendalikan dari HP atau komputer dalam Wi-Fi yang sama, memakai alamat dan PIN atau kode QR
- **Input MIDI**: berikutnya, sebelumnya, hapus, kosongkan, dan hapus semua (diuji dengan loopMIDI)
- **Output OSC dan MIDI** (beta): belum diuji dengan kontroler dan perangkat eksternal
- **Output NDI**: kirim output lewat jaringan ke perangkat lunak yang mendukung NDI ([ndi.video](https://ndi.video))
- **Output Spout**: bagikan output ke perangkat lunak yang mendukung Spout di Windows

<p align="center">
  <img src="docs/images/Screenshot1.png" alt="Ruang kerja kosong, siap menyusun ibadah" width="49%">
  <img src="docs/images/Screenshot2.png" alt="Ruang kerja dengan lagu dan ayat sesuai urutan ibadah" width="49%">
</p>
<p align="center">
  <img src="docs/images/Screenshot3.png" alt="Jendela output proyektor" width="49%">
  <img src="docs/images/Screenshot4.png" alt="Tampilan ayat Alkitab" width="49%">
</p>

## Unduh (Windows)

Dapatkan installer terbaru dari [halaman Rilis](https://github.com/Kornelius1/lentera-worship/releases/latest).
Kami menyarankan file `-setup.exe` untuk sebagian besar pengguna. File `.msi` untuk instalasi terkelola.

> **Tentang peringatan Windows:** Anda mungkin melihat "Windows protected your PC".
> Klik **More info**, lalu **Run anyway**. Peringatan ini muncul karena aplikasi
> belum ditandatangani secara digital (tanpa sertifikat berbayar), bukan karena berisi virus.

> **Keamanan remote web:** remote web memakai HTTP biasa dan tidak terenkripsi. Gunakan hanya di jaringan yang Anda percaya, dan hindari Wi-Fi publik atau bersama saat acara berlangsung.

### Verifikasi unduhan Anda

Setiap halaman rilis mencantumkan checksum SHA256. Untuk memeriksa file di PowerShell:

```powershell
Get-FileHash .\<nama-file> -Algorithm SHA256
```

Bandingkan hasilnya dengan checksum di halaman rilis.

## Konten dan hak cipta

Lisensi di bawah hanya mencakup kode aplikasi. Lirik lagu dan terjemahan Alkitab
mungkin dilindungi hak cipta. Pastikan Anda berhak menggunakan konten yang Anda tambahkan.

## Terjemahan Alkitab

Aplikasi mengunduh terjemahan Alkitab dari [eBible.org](https://ebible.org). Setiap terjemahan memiliki lisensinya sendiri:

| Terjemahan                           | Lisensi       |
| ------------------------------------ | ------------- |
| TSI (Terjemahan Sederhana Indonesia) | CC BY-SA 4.0  |
| BFA (Alkitab Gratis untuk Semua)     | CC BY-SA 4.0  |
| BSB (Berean Standard Bible)          | Domain publik |
| WEB (World English Bible)            | Domain publik |

Aplikasi menggunakan internet untuk mengunduh terjemahan ini. Lisensinya terpisah
dari lisensi proyek ini.

## NDI

Output NDI bersifat opsional saat membangun dari kode sumber (`--features ndi`). Installer rilis
sudah menyertakannya dan memuat runtime NDI (`Processing.NDI.Lib.x64.dll`) dari NDI SDK
milik Vizrt NDI AB. Pustaka tersebut berlisensi di bawah
[NDI SDK License Agreement](http://ndi.link/ndisdk_license)
dan **tidak** termasuk dalam lisensi proyek ini.

NDI® adalah merek dagang terdaftar milik Vizrt NDI AB. [ndi.video](https://ndi.video)
Lentera Worship tidak berafiliasi dengan dan tidak didukung oleh Vizrt NDI AB.

**Membangun dari kode sumber dengan NDI:** pasang NDI SDK, salin `Bin\x64\Processing.NDI.Lib.x64.dll`
dari SDK ke `src-tauri/libs/`, lalu jalankan (dari folder `lentera-worship`):

```bash
cargo tauri build --features ndi --config src-tauri/tauri.ndi.conf.json
```

## Membangun dari kode sumber

Persyaratan: [Rust](https://rustup.rs) 1.90 atau lebih baru, [Node.js](https://nodejs.org),
dan Tauri CLI.

```bash
cargo install tauri-cli --version "^2" --locked
cd lentera-worship
npm install
cargo tauri dev
cargo tauri build
```

Gunakan `cargo tauri dev` untuk menjalankan dalam mode pengembangan, dan `cargo tauri build` untuk membangun installer.

Membangun aplikasi hanya diizinkan untuk penggunaan nonkomersial dari kode sumber yang tidak diubah.

## Privasi

Lentera Worship tidak mengumpulkan atau mengirimkan data pribadi. Satu-satunya aktivitas
jaringan adalah mengunduh terjemahan Alkitab dari eBible.org saat Anda memilihnya, output NDI dan Spout
opsional di jaringan lokal, serta kontrol remote web, OSC, dan MIDI opsional di jaringan lokal.

## Kontribusi

Laporan bug dan saran diterima melalui Issues. Pull request tidak diterima.

## Dukung proyek ini

Lentera Worship saat ini gratis untuk penggunaan nonkomersial. Kalau terbantu, Anda bisa mendukung pengembangannya lewat [Saweria](https://saweria.co/lenteraworship).

## Lisensi

Mulai v0.1.8, Lentera Worship dilisensikan di bawah [PolyForm Strict 1.0.0](LICENSE). Aplikasi ini gratis untuk penggunaan nonkomersial, termasuk ibadah gereja. Anda tidak boleh mengubah, mendistribusikan ulang, atau menjualnya tanpa izin tertulis. Komponen pihak ketiga tetap memakai lisensinya masing-masing, lihat [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## Pihak ketiga

Komponen pihak ketiga tidak dicakup oleh lisensi PolyForm Strict dan tetap memakai lisensinya masing-masing, termasuk FFmpeg (LGPL 2.1 atau lebih baru), SpoutLibrary, runtime NDI, dan Font Awesome Free. Lihat [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) untuk rincian dan tautan sumber.
