# Catatan perubahan

Semua perubahan penting CheesEnv dicatat di sini, dengan terjemahan bahasa
Inggris di [`CHANGELOG.en.md`](CHANGELOG.en.md). Aplikasi menampilkan versi
yang sesuai bahasa di Pengaturan: sebelum pembaruan dipasang, sekali sesudahnya
("Apa yang baru"), dan kapan saja di Pengaturan → Riwayat perubahan.

Nomor versi memakai format `besar.medium.minor`
([Semantic Versioning](https://semver.org/lang/id/)):

- **besar**: perubahan yang membuat data, konfigurasi, atau cara pakai lama
  tidak cocok lagi (`npm version major`).
- **medium**: fitur baru yang tetap cocok dengan versi sebelumnya
  (`npm version minor`).
- **minor**: perbaikan bug dan penyesuaian kecil (`npm version patch`).

Cara menulis:

- Catat di bagian **Belum dirilis** di kedua file, dengan kategori
  `Ditambahkan`, `Diubah`, `Diperbaiki`, atau `Dihapus` (juga `Keamanan` dan
  `Usang` bila perlu). Di `CHANGELOG.en.md` kategorinya `Added`, `Changed`,
  `Fixed`, `Removed`, `Security`, `Deprecated`.
- Satu poin = satu perubahan yang terasa oleh pengguna, satu kalimat pendek,
  tanpa detail teknis.
- `npm version …` memindahkan isinya ke versi baru beserta tanggalnya.

## [Belum dirilis]

## [0.7.2] - 2026-12-17

### Diubah

- CheesEnv pindah ke `github.com/pipsyrs/cheesenv`. Perbarui ke versi ini agar
  daftar modul terbaru tetap bisa dimuat.
- Installer dan aplikasi kini mencantumkan pipsyrs sebagai penerbit.

## [0.7.1] - 2026-12-13

### Diubah

- Kunci tanda tangan daftar modul diganti. Perbarui ke versi ini agar modul
  baru (termasuk Go) dan pembaruan modul muncul di Pusat Module.
- Jika daftar modul terbaru tidak bisa dimuat, Pusat Module tetap menampilkan
  daftar tersimpan, tidak lagi kosong dengan pesan galat.

## [0.7.0] - 2026-12-13

### Ditambahkan

- Runtime Go (1.27 dan 1.26) di Pusat Module, dengan perintah `go` dan
  `gofmt` yang bisa ditambahkan ke PATH.
- Saat menambahkan perintah ke PATH dan komputer sudah punya versi lain
  (mis. Node.js dari sistem), kamu bisa memilih memakai yang sudah ada atau
  yang dari CheesEnv; lokasi dan versinya ditampilkan.
- Setelah ditambahkan ke PATH, CheesEnv memeriksa program mana yang benar-benar
  dijalankan terminal baru, dan memberi tahu bila masih kalah oleh program lain.

### Diubah

- Pusat Module langsung menampilkan semua versi di setiap module, tanpa tombol
  "Pilih versi".
- Filter Pusat Module cukup "Semua" dan "Terpasang".
- Perintah CheesEnv kini selalu berada paling depan di PATH: juga di login
  shell zsh, sh/dash, dan aplikasi desktop Linux, tanpa entri ganda di shell
  bersarang.

### Diperbaiki

- `git` di macOS dan Linux kini bisa clone, fetch, dan push lewat HTTPS.
- `pip` dari Python di Windows kini bisa ditambahkan ke PATH dan dipakai
  (instalasi lama ikut diperbaiki).

### Keamanan

- File start-up shell yang berupa symlink (dotfiles) atau privat (mis. izin
  600) tetap seperti semula saat PATH diubah.

## [0.6.1] - 2026-12-07

### Diperbaiki

- `php artisan serve` dari terminal mana pun di Windows tidak lagi gagal
  dengan "Failed to listen" (PHP yang baru dipasang).

## [0.6.0] - 2026-12-07

### Ditambahkan

- Project tidak harus PHP lagi: saat membuat project, pilih jenisnya (Statis,
  PHP, Node.js, atau Python) dari modul yang terpasang, lengkap dengan file
  awal yang langsung jalan.
- Project Node.js dan Python dibuka di `<nama>.test` lewat port aplikasinya
  (termasuk hot reload), dan versi runtime-nya bisa dipilih per project;
  terminal project memakai versi itu.

### Diubah

- Jenis, versi runtime, dan port project bisa diganti langsung di kartunya.
  Project lama tetap jalan seperti sebelumnya.

## [0.5.0] - 2026-12-06

### Dihapus

- Modul Docker CLI dan Docker Compose dihapus dari Module Hub. Versi yang
  sudah terpasang dihapus otomatis saat aplikasi dibuka, termasuk perintahnya
  di PATH dan entri CheesEnv di konfigurasi Docker (`~/.docker/config.json`).
  Docker Desktop atau instalasi Docker lain tidak disentuh.

## [0.4.3] - 2026-12-06

### Diperbaiki

- Windows: perintah yang ditambahkan ke PATH (git, node, php, python,
  docker, …) kini bisa dijalankan oleh semua program, bukan hanya terminal.
  Sebelumnya npm (`npm version`), sebagian ekstensi VS Code dan tool lain
  gagal dengan `spawn EINVAL`. Perintah lama diperbarui otomatis saat
  aplikasi dibuka.

## [0.4.2] - 2026-12-06

### Ditambahkan

- Modul Docker Compose: `docker compose` dan `docker-compose` bisa dipakai
  dari terminal mana pun. CheesEnv mendaftarkannya ke konfigurasi Docker
  (`~/.docker/config.json`) dan menghapusnya lagi saat modul di-uninstall.

### Diubah

- Deskripsi modul Docker kini menjelaskan bahwa modul itu hanya CLI dan butuh
  Docker Engine (Docker Desktop, WSL2 atau engine remote).

## [0.4.1] - 2026-12-06

### Diubah

- Logo Git dan Docker di Module Hub kini memakai logo resminya.

### Diperbaiki

- pgAdmin tidak lagi mengunduh ulang setiap kali aplikasi dibuka; dependensi
  khusus Windows yang kurang sudah dilengkapi.
- Di Windows dengan dukungan path panjang yang belum aktif, CheesEnv kini
  menawarkan untuk mengaktifkannya (butuh izin administrator) lalu memasang
  pgAdmin, alih-alih gagal diam-diam.

## [0.4.0] - 2026-12-06

### Ditambahkan

- Module Git (portabel) dan Docker CLI di Module Hub.
- Setelah memasang module yang punya perintah (PHP, Node.js, Git, Docker, …),
  CheesEnv menawarkan untuk menambahkannya ke PATH global agar bisa dipakai di
  terminal mana pun; bisa juga dari Pengaturan → Terminal (PATH).
- Di Windows, module yang membutuhkan Microsoft Visual C++ Redistributable
  (PHP, Apache, MySQL) menawarkan untuk memasangnya bila belum ada.
- Daftar Unduhan di sidebar menampilkan semua yang sedang diunduh dan
  dipasang beserta progresnya, dari halaman mana pun.

### Diubah

- Installer dan aplikasi kini mencantumkan Kovra Labs sebagai penerbit.

### Diperbaiki

- Perintah `php` kini tersedia di luar terminal bawaan, dengan ekstensi umum
  (openssl, mbstring, curl, …) aktif di Windows.

## [0.3.0] - 2026-12-02

### Ditambahkan

- Tombol Code Editor di setiap kartu project untuk membuka folder project di
  VS Code, Cursor, Zed, Sublime Text, PhpStorm, atau editor lain yang terpasang;
  editornya bisa dipilih di Pengaturan → Umum.
- Pintasan keyboard terminal (salin, tempel, tab baru, tutup tab, pindah tab,
  bersihkan layar) bisa diatur di Pengaturan → Pintasan terminal.

### Diubah

- Tampilan menyesuaikan jendela kecil: menu samping menjadi ikon saja, dan
  tombol di kartu project, toolbar Log, serta baris Pengaturan tidak lagi
  bertumpuk atau terpotong.
- Daftar log dikelompokkan per module, dengan nama yang jelas seperti
  Output service, Error, dan Akses.

## [0.2.0] - 2026-11-27

### Ditambahkan

- Pilihan warna aksen (Keju, Biru, Teal, Ungu) di Pengaturan → Umum.
- Opsi "Jalankan saat komputer menyala": CheesEnv terbuka di tray saat login.
- Modul Composer di Module Hub, lengkap dengan PHP CLI sendiri; perintah
  `composer` tersedia di terminal.

## [0.1.0] - 2026-11-27

### Ditambahkan

- Rilis pertama CheesEnv: kelola web server, runtime, dan database lokal di
  Windows, macOS, dan Linux.
- Module Hub: nginx, Apache, PHP, Node.js, Python, MySQL, MariaDB,
  PostgreSQL, MongoDB, dan Redis, plus phpMyAdmin dan pgAdmin yang terpasang
  otomatis bersama database-nya.
- Projects: setiap folder di `~/CheesEnv/www` langsung bisa dibuka di
  `nama-folder.test`, dengan versi PHP per project.
- HTTPS lokal untuk domain `.test` tanpa peringatan browser.
- Linux: project bisa dibuka tanpa `:8080` (port 80 dan 443).
- Terminal bawaan dengan tab; Node.js dan Python versi default juga bisa
  dipakai dari terminal biasa.
- Ikon di tray sistem; menutup jendela membiarkan service tetap berjalan.
- Pembaruan otomatis dengan catatan perubahan: lihat isinya sebelum memasang,
  ringkasan "Apa yang baru" setelahnya, dan riwayat lengkap di Pengaturan.
