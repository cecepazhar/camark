# Changelog

Semua perubahan penting yang dilakukan pada CAMark akan didokumentasikan dalam file ini.
Format ini mengacu pada [Keep a Changelog](https://keepachangelog.com/id/), dan proyek ini mematuhi [Semantik Versioning](https://semver.org/lang/id/).

---

## [Unreleased]
### Changed
- **Free dan Pro dipisah**: perintah ekspor PDF dan aksi AI Co-Pilot pindah ke plugin di repo privat `camark-pro`. Repo ini menjadi edisi Community yang gratis. Lihat ADR 0004.
- Pengaturan menampilkan isian kunci lisensi hanya di aplikasi resmi; build Community mengarahkan ke situs CAMark.
- Daftar fitur Pro di Pengaturan tidak lagi menyebut fitur gratis (brankas, ekspor HTML) atau sinkronisasi cloud.

### Fixed
- **Backup kini memuat dokumen brankas.** Sebelumnya berkas `.cafbackup` hanya berisi profil dan catatan internal, sehingga dokumen brankas tidak ikut. **Buat ulang backup Anda dengan versi ini.**
- Restore ke brankas baru kini berfungsi, melaporkan kegagalan, dan bersifat semua-atau-tidak-sama-sekali. Dokumen yang sudah diubah tidak ditimpa; versi cadangannya ditambahkan sebagai salinan "(backup)".
- Ketikan terakhir tidak lagi hilang saat pindah atau menutup tab, membuka file lain, mengunci brankas, memasang update, atau menutup aplikasi.
- Gagal menyimpan kini menampilkan pesan dan dokumen tetap ditandai belum tersimpan. Bila dokumen itu akan ditinggalkan, CAMark bertanya dulu.
- Akhir baris Windows (CRLF) kini dipertahankan saat menyimpan. Sebelumnya mengedit berkas seperti `.bat` atau `.ini` mengubah semua barisnya menjadi LF.
- **Path Windows ditangani dengan benar.** Nama tab, breadcrumb, folder induk, tautan antar-catatan, dan pindah/ganti nama berkas kini bekerja dengan `\`, akar drive (`C:\`), dan folder jaringan (`\\server\share`). "Simpan salinan" saat konflik kini menyimpan di folder berkas aslinya.
- Tab, bookmark, dan workspace yang tersimpan dari versi lama disesuaikan otomatis.
- "Tampilkan di Explorer" membuka folder yang benar, dan ekspor HTML menyarankan folder dokumen, bukan `/tmp`.
- Pesan gagal aktivasi kini diterjemahkan; sebelumnya kode errornya tidak pernah cocok.
- `cargo fmt --check` di Windows tidak lagi gagal karena akhir baris CRLF.

### Removed
- Tombol aktivasi kunci founder, serta form login akun yang belum berfungsi di layar kunci dan Pengaturan.

---

## [v1.1.5] - 2026-12-16
### Added
- **Splash window ala CAFramework**: kartu frameless gelap dengan logo bernapas, nama CAMark, tagline, badge versi dari package info, progress bar cyan, dan footer "Cecep Azhar - Founder Fathforce Studio" / "www.fathforce.com". Jendela splash terpisah muncul sebelum jendela utama; langkah boot diteruskan lewat `splash_step`, dan `splash_ready` menampilkan jendela utama yang maximized. In-page boot splash tetap dipakai sebagai fallback/overlay.

---

## [v1.1.4] - 2026-12-09
### Fixed
- **Tautan file dengan nomor baris**: inline code seperti `` `bank-produk/file.md #51` `` kini otomatis menjadi tautan yang membuka file pada baris 51. Referensi `#L51`, path relatif terhadap dokumen aktif, dan tautan Markdown `file.md#51` juga didukung.

---

## [v1.1.3] - 2026-12-09
### Fixed
- **Preview & Split kosong setelah pindah mode**: konten kini dirender ulang saat container preview ter-bind atau mode berubah dari Live/Editor ke Preview/Split. Jalur error juga selalu menulis kartu error ke container yang terlihat.
- **Tabel GFM di Live Smart**: tabel dirender sebagai widget tabel read-only saat kursor di luar tabel, dan kembali ke source Markdown saat kursor masuk. Link serta marker heading/list tidak lagi menampilkan sintaks mentah saat tidak diedit.
- **Tipografi preview**: lebar baca dibatasi 1100px/78ch, tabel dan blok kode memakai lebar penuh, header tabel sticky, dan padding Split disamakan.
- **Fallback worker render**: jika Web Worker parser gagal atau tidak merespons dalam 1,5 detik, preview otomatis dirender di main thread; CSP juga mengizinkan `worker-src 'self' blob:`.

---

## [v1.1.2] - 2026-11-26
### Fixed
- **Crash "cannot move state from Destroyed" (Windows)**: CAMark crash saat Windows mengakhiri sesinya (shutdown, restart, sign-out, atau installer/updater menutup aplikasi yang sedang berjalan lewat Restart Manager), lalu menampilkan dialog laporan error pada pembukaan berikutnya. Penyebabnya, `tao` 0.35 menandai event loop `Destroyed` pada `WM_ENDSESSION` sementara loop masih berjalan. CAMark kini menangani pesan tersebut sendiri dan keluar dengan bersih.
- **Dialog Laporan Error**: Judul bagian kini "Pesan kesalahan", lokasi error ditampilkan (sebelumnya hanya label "Location"), dan subjudul tidak lagi menyatakan aplikasi sudah dipulihkan.

---

## [v1.1.1] - 2026-11-25
### Added
- **Tombol di Empty State Vault**: "Belum ada catatan di Vault" kini disertai tombol **Catatan brankas baru**.

### Changed
- **Teks Antarmuka Dwibahasa Penuh**: ±100 teks yang sebelumnya ditulis langsung (panel Hana AI, AI Action Bar, tab dokumen, Quick Switcher, Outline, Presentasi, Graph & Knowledge, Command Palette, error Mermaid, tab Pro & Lisensi, kartu Ambient) dipindah ke kamus i18n dan kini mengikuti bahasa yang dipilih (EN/ID).
- **Nama Asisten Konsisten**: Sapaan pembuka kini memperkenalkan diri sebagai **Hana AI**, sama dengan tombol dan judul panel.
- **Panel Hana AI Tidak Menutupi Status Bar**: Panel dan gelembung AI berhenti di atas status bar.

### Fixed
- **Tautan Vault Membuka File Tree**: Membuka `/vault` (atau `?mode=vault`) kini benar-benar membuka panel Vault; sebelumnya efek sinkronisasi panel langsung keluar lagi dari mode Vault.

---

## [v1.1.0] - 2026-11-25
### Added
- **Splash & Progres Boot**: Layar pembuka bergaya keluarga CA (CAPost) yang tampil di frame pertama — logo dengan cincin "bernapas", progress bar, langkah dwibahasa (Memuat workspace → Menyiapkan editor → Memuat font → Siap), minimal 1 detik dan maksimal 3 detik.

### Changed
- **Auto-Maximize Tanpa Kedip**: Jendela disembunyikan sampai halaman (splash) siap, lalu tampil langsung dalam keadaan maximized. Tidak ada lagi layar putih WebView2 maupun lompatan dari 1200×800 ke layar penuh. Timer cadangan 2,5 detik memastikan jendela tetap muncul.
- **Startup Lebih Ringan**: KaTeX (~260 KB) kini dimuat saat dibutuhkan dan dipanaskan di splash; JavaScript statis halaman editor turun dari 1.344 KB menjadi 1.090 KB (−19%).
- **Toolbar Format Responsif**: Kontrol Outline, Presentasi, dan Zen selalu terlihat di panel sempit (mode Split); label disembunyikan otomatis dan alat format dapat digulir.

### Fixed
- **Teks Preview Dark Mode Tidak Terbaca**: Selektor `:global(.dark)` di `app.css` tidak valid di CSS global sehingga seluruh aturan warna dark mode dibuang; judul dan teks preview tampil gelap di atas latar gelap.
- **Rumus KaTeX Tampil Ganda**: Stylesheet KaTeX tidak pernah dimuat sehingga fallback MathML ikut terlihat di samping rumus.
- **Editor Pucat di Light Mode**: Tema `oneDark` CodeMirror kini mengikuti tema aplikasi (light/dark) dan berganti secara langsung.
- **Diagram Mermaid di Light Mode**: Diagram memakai tema terang/gelap sesuai aplikasi dan di-render ulang saat tema diganti.
- **Teks Campur Bahasa**: Tab "Pro & License" dan tombol perluas/kecilkan sidebar kini mengikuti bahasa yang dipilih.

---

## [v1.1.0-beta.1] - 2026-11-22
### Added
- **Rust Pro Gate Enforcement (F3-03 / M-05)**: Perlindungan fitur Pro dipindahkan sepenuhnya ke backend Rust melalui `caf_core::pro::require_pro`, `require_pro_feature`, dan perintah IPC `verify_pro_feature`. Mode Zen, Presentasi Marp, Aksi AI Kontekstual, dan Ekspor PDF Skripsi ditolak tegas di kernel IPC apabila lisensi belum Pro.
- **Export PDF Cetak & Template Skripsi (F3-02 / F3-04)**: Pipeline cetak WebView (@media print) menyembunyikan elemen editor, menjaga batas kotak callout, rumus KaTeX, diagram Mermaid SVG, dan catatan kaki. Dilengkapi template Skripsi Akademik Indonesia (A4, margin 4-4-3-3 cm, Times New Roman 12pt, spasi 1,5).
- **Quick Switcher Ctrl+O (F3-05 / S-01)**: Dialog navigasi cepat fuzzy matching pada nama dan path berkas catatan, prioritas berkas terakhir dibuka pada urutan teratas.
- **Workspace Search Ctrl+Shift+F (F3-06 / S-02)**: Mesin pencarian teks seluruh workspace dengan direct scan berkecepatan tinggi di Rust, memindai 5.000 berkas catatan dalam 0.33 detik.
- **Wikilinks, Backlinks & Graph View (F4-01..F4-04)**: Resolusi tautan `[[Catatan#Heading|Alias]]`, panel backlinks dengan konteks kutipan baris, deteksi unlinked mentions, penggantian nama berkas yang memperbarui tautan masuk, dan visualisasi graf relasi 2D.
- **Dokumentasi Pengguna Dwibahasa (F4-05)**: Panduan resmi pengguna id/en (`docs/user-guide.id.md` & `docs/user-guide.en.md`) mencakup fitur Free vs Pro, pintasan keyboard, dan toleransi lisensi offline 7 hari.

---

## [v1.0.17] - 2026-10-15
### Added
- **Dukungan File Teks & Kode Non-Markdown**: Pengguna kini dapat langsung membuka dan mengedit file teks, konfigurasi, dan kode sumber dari File Tree Workspace.
- **Dynamic Syntax Highlighting**: Mesin CodeMirror 6 kini memuat dan menonaktifkan extension compiler otomatis (compartment) untuk berbagai bahasa saat tab dokumen dipindah:
  - Rust (`.rs`)
  - Python (`.py`, `.pyw`)
  - JavaScript & TypeScript (`.js`, `.mjs`, `.cjs`, `.ts`, `.mts`, `.cts`, `.jsx`, `.tsx`)
  - JSON (`.json`, `.jsonc`, `.json5`)
  - HTML, Svelte, Vue (`.html`, `.htm`, `.svg`, `.svelte`, `.vue`)
  - CSS, Sass, Less (`.css`, `.scss`, `.sass`, `.less`)
- **Custom File Tree & Tab Icons**: Setiap tipe berkas kini menampilkan ikon identitas yang unik dan berwarna (mis. badge `RS` oranye, `PY` kuning, `JS` cyan, `{}` amber, `⚙` ungu, `<>` rose).
- **Expanded MIME & OS Associations**: Ekstensi file baru ditambahkan secara dinamis di sistem backend `fs_workspace.rs` dan terintegrasi penuh dengan sistem OS (Open With / Right-Click context menu).

---

## [v1.0.16] - 2026-10-15
### Changed / Fixed
- **Pro Feature Gating**: Semua elemen antarmuka Pro (Pilih Avatar Profil & Pro Ambient Glow) kini benar-benar disembunyikan kecuali untuk pelanggan aktif.
- **Removed Family Tab**: Menu "Family (Keluarga)" dihilangkan secara absolut dari bar navigasi atas untuk fokus pada penggunaan profesional, pribadi, dan tim enterprise.
- **License Sanitization**: Field placeholder pada Lisensi Pro yang berisi key dummy (`sk-pro-...`) telah dibersihkan.
- **Local AI Proxy Routing (9Router)**: Endpoint AI secara default diarahkan ke local proxy `9Router` (`http://127.0.0.1:20128/v1`) untuk mengoptimalkan performa dan keamanan data lokal Indonesia.

---

## [v1.0.15] - 2026-10-15
### Fixed
- **Database Re-key Bug (Critical)**: Ditemukan dan diperbaiki bug pada logika *rekey* (perubahan master password) brankas SQLCipher yang secara tak terdampak menyebabkan database terhapus/loss (data wiping).
- **Pro Status Load**: Status lisensi Pro Pro sekarang dimuat secara reaktif secara akurat ketika aplikasi baru dibuka.
- **Activation Button Contrast**: Memperbaiki masalah tombol *Activate License* yang terlihat terlalu samar/dimatikan pada tema Light (kontras).

---

## [v1.0.14] - 2026-10-14
### Added / Changed
- **Adopsi Design System `@cecepazhar/caui`**: Kamark telah sepenuhnya beralih menggunakan modul desain CADS & `@cecepazhar/caui` dengan kontrol modern, termasuk:
  - `CaToggleSwitch`
  - `CaInputBox`
  - `CaButton`
  - `CaModal`
  - `CaBadge`
- **Founder Lifetime Unlock Protocol**: Porting protokol *pro founder lifetime unlock* dari CATerm. Pelanggan Pro akan diberikan badge "Lifetime Unlock" dan akses penuh ke Pro Avatar, Ambient Glow (RGB Chroma Underglow, Outer Glow Work Area), serta Pro Features.

---

## [v1.0.13] - 2026-10-14
### Fixed
- **Vault Data Cache Sync**: Cache memori sementara (`vaultDocs`) pada sisi React kini ditetaskan secara reaktif ketika autosave terjadi pada latar belakang.
- **Tab Loading Refresh**: Memuat tab dokumen yang baru saja dibuka akan secara otomatis memuat *in-memory* cache vault terbaru.
- **Auto-Flush on Tab Switch**: Dokumen brankas akan dikunci & disinkronkan secara otomatis dan aman ke `camark.db` SQLCipher saat pengguna beralih antar tab dokumen.

---

## [v1.0.12] - 2026-10-14
### Fixed
- **Eliminasi Startup Flicker**: Perbaikan masalah kedipan UI pada saat aplikasi pertama kali dibuka.
- **Default Split Mode & Persisted View Mode**: Aplikasi secara default menggunakan Split Mode, dan preferensi layar pengguna akan dipertahankan dengan benar tanpa *force* preview saat *restart*.

---

## [v1.0.11] - 2026-10-14
### Added / Changed
- **Save Indicator Movement**: Status bar penyimpanan (`Saved` / `Unsaved`) dipindah ke pojok status bawah (footer bar) secara elegan.
- **Vault Master Password Lock Cycle**: Siklus *lock* & *unlock* brankas dengan Master Password berjalan mulus tanpa *hang*.
- **Sequential Files Naming**: Nomenklatur file tanpa nama secara otomatis menjadi `files-1.md`, `files-2.md`, dst.
- **Smooth TOC Anchor Scroll**: Peta hierarki dokumen (Outline) kini menggunakan fitur *smooth scrolling* untuk berpindah antar heading.

---

## [v1.0.10] - 2026-10-14
*(Internal milestone)*
### Fixed
- **Auto-save Data Persistence & Version Automation**: Perbaikan tag input pada `vault_save_document` agar tidak *drop*, dan penambahan script otomatis `bump-version.sh`.

---

## [v1.0.9] - 2026-10-14
### Removed / Added
- **Hilangkan Hana AI Top-Bar Button**: Tombol *Hana AI* dipindahkan dan disatukan ke *right-side drawer* dan Contextual Bar AI.
- **AI i18n Status Greeting**: Status *greeting* pada panel AI kini secara dinamis mengikuti *locale* yang dipilih pengguna (Indo/Inggris).

---

## [v1.0.8] - 2026-10-14
### Added / Fixed
- **100% EN/ID Translations**: Seluruh teks pada seluruh bagian aplikasi CAMark telah diterjemahkan ke dalam Bahasa Indonesia secara 100% lengkap.
- **Nautilus Select Reveal**: Integrasi satu-klik *Show in File Manager* untuk pengguna Linux GNOME/Nautilus (dan Explorer/Finder untuk platform lain).
- **Light Mode Contrast Fixes**: Perbaikan bug teks yang sulit dibaca pada tema Light Mode.
- **Eliminasi Blank Editor DOM Drop**: Perbaikan *crash* / hilang tampilan editor secara berkala saat ganti dokumen cepat.

---

## [v1.0.7] - 2026-10-14
*(Prestasi & Fitur)*
### Added
- **Custom Tab Context Menu**: Menu klik kanan pada bilah Tab Dokumen (`Close`, `Close Others`, `Close to Right`).
- **Reveal File in OS Manager**: Integrasi fitur bawaan untuk menyorot file pada *File Manager OS*.

---

## [v1.0.6] - 2026-10-14
*(Grand Unification Architecture & Performance)*
### Added
- **Unified Studio Header**: Desain *unified top bar* dengan bilah tab dokumen aktif yang sangat elegan & ringkas.
- **Right-Side Drawer AI Copilot**: Panel AI dipindahkan ke samping kanan sebagai *overlay* dengan animasi transisi halus.
- **Editor Performance Optimizations**: Pengoptimalan render live-preview & sync scrolling secara signifikan.

---

## [v1.0.5] - 2026-10-13
*(Prestasi & Fitur)*
### Added
- **AI Endpoint Testing & Streamline Editor**: Perbaikan *streamlining* pada *layout* editor.
- **Connection Testing UI**: Pengujian koneksi secara real-time pada *settings* AI API Endpoint OpenAI-compatible (Ollama, vLLM, 9Router).
- **Default Preview View Mode**: Dokumen yang baru saja dibuka secara default langsung ditampilkan dalam mode Live Preview.

---

## [v1.0.4] - 2026-10-13
*(Prestasi & Fitur)*
### Changed
- Optimasi kecepatan respons editor dan perbaikan asosiasi default file pada sistem operasi.

---

## [v1.0.3] - 2026-10-08
*(Prestasi & Fitur)*
### Added / Fixed
- **Open With Launch Crash Fix**: Ditemukan dan diperbaiki *crash* saat *double-click* / integrasi *Open With* dari *File Manager*.
- **Marp Presentation Mode**: Konversi instan Markdown menjadi Slide Presentasi Layar Penuh yang mendukung keyboard.
- **Document Outline Navigator (TOC)**: Panel navigasi hierarki heading dokumen (`H1` s.d. `H6`).
- **Pro Shell Integration**: Integrasi dasar *billing/pro* pada *shell* aplikasi CAMark.

---

## [v1.0.1] - 2026-10-08
*(Inisialisasi Rilis v1.0)*
### Added
- **Standar Rilis Desktop v1.0**: Penyesuaian nama binary mandiri `camark` dan pembersihan IPC shell.
- **Inisialisasi Peluncuran**: Pengaturan pratinjau dokumen default dan optimasi IPC single-instance.

---

## [v0.1.3] - 2026-10-08
*(Prestasi & Fitur)*
### Added
- **CATerm Pro Modern Visual Standard**: Penyegaran UI CAMark untuk mengikuti standar visual `Dark Obsidian`, aksen *Cyan*, serta *ambient RGB glow*.
- **Synchronous Live-Scroll Engine**: Sinkronisasi per-pixel antara Editor CodeMirror & Live Preview 60 FPS.
- **Table Auto-Formatter & Smart Paste**: Tooling untuk konversi data clipboard (Excel / HTML) menjadi tabel GFM Markdown.
- **Native PDF Print Export & Contextual AI Copilot**: Integrasi *printing* PDF & AI Contextual *action-bar* langsung di dokumen.

---

## [v0.1.2] - 2026-10-08
*(Prestasi & Fitur)*
### Added
- **Synchronous Live-Scroll Engine & Native PDF Print**.

---

## [v0.1.0-dev] - 2026-10-04
### Added
- Arsitektur multi-profil dengan *PIN unlock* & RBAC.
- *Sovereign Zero-Knowledge* Storage via SQLCipher 4 + Argon2id (key-wrapping 2 lapis, BIP-39 recovery 24 kata).
- UI Shell Svelte 5 Runes (dark/light theme, i18n ID/EN, command palette).
- Generik AI context scrubber & panel asisten.
- Sinkronisasi struktur tabel dengan UUIDv7 & audit `change_log` otomatis.
- `caf-xtask` developer tooling (`codegen`, `guard`, `new-app`).
