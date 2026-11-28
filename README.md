# Stayloka Admin

Backend Rust (`server/`) dan CMS Stayloka Console (`cms/`).

## Kebutuhan

- Rust stable. Di Windows perlu Visual Studio Build Tools (C++) **dan Windows SDK**.
- Node.js 24.
- MySQL 8.4, atau MariaDB 10.4 untuk pengembangan lokal.

Di Windows, jalankan `cargo` dari PowerShell. Di Git Bash, program `link` bawaan Git
menimpa linker MSVC sehingga build gagal.

## Setup sekali saja

1. Salin `deploy/dev-db.sql`, ganti kata sandinya, lalu jalankan dengan akun admin database.
2. Salin `server/.env.example` menjadi `server/.env`, isi kata sandi yang sama.
3. Jalankan migrasi: `cd server; cargo run -- migrate`
4. Beri hak user aplikasi: jalankan `deploy/grants.sql` pada database `stayloka`
   dengan akun admin database.
5. Buat data contoh (kata sandi minimal 10 karakter):

   ```powershell
   $env:STAYLOKA_PASSWORD = "<kata sandi pilihan Anda>"
   cargo run -- seed-demo owner@example.test
   ```

   Super admin dibuat dengan `cargo run -- create-admin <email>`.

## Menjalankan

```powershell
cd server; cargo run          # API di http://127.0.0.1:8080
cd cms; npm install; npm run dev   # CMS di http://localhost:5173
```

Buka CMS lewat `localhost`, bukan `127.0.0.1`. Alamatnya harus sama dengan `CMS_ORIGIN`.

## Uji manual (tahap 2)

Buka tiga terminal PowerShell di root proyek.

1. **Sekali saja**, buat akun owner contoh (properti, langganan 5 TV selama 30 hari):

   ```powershell
   cd server
   $env:STAYLOKA_PASSWORD = "<kata sandi minimal 10 karakter>"
   cargo run -- seed-demo owner@example.test
   Remove-Item Env:STAYLOKA_PASSWORD
   ```

2. Terminal 1, API: `cd server; cargo run`
3. Terminal 2, CMS: `cd cms; npm run dev`, lalu buka <http://localhost:5173> dan masuk.
4. Terminal 3, TV tiruan: `node scripts/fake-tv.mjs --cepat`

| Langkah | Hasil yang diharapkan |
| --- | --- |
| Kamar & TV: tambah kamar | Kamar muncul di daftar |
| Masukkan kode dari TV tiruan, pilih kamar | TV tiruan menulis "Terhubung ke ..."; TV tampil Online (daftar disegarkan tiap 15 detik) |
| Beranda: ubah nama properti | Muncul "Ada perubahan yang belum terbit"; layar TV **belum** berubah |
| Klik "Terbitkan ke TV" | Dalam beberapa detik TV tiruan menulis nama baru |
| Kamar & TV: ubah nama kamar | TV tiruan menulis nama kamar baru |
| Hentikan TV tiruan (Ctrl+C), tunggu 3 menit | TV tampil Offline |
| Jalankan lagi TV tiruan dan hubungkan | Muncul pendaftaran TV baru (TV tiruan tidak menyimpan identitas) |
| Cabut TV | TV tiruan menulis "sudah dicabut" lalu berhenti |

Tanpa `--cepat`, TV tiruan melapor setiap 30-60 detik seperti TV asli.
Kuota habis? Cabut TV yang tidak dipakai.

## Uji manual (tahap 3)

Jalankan API, CMS, dan TV tiruan seperti di atas. Siapkan satu gambar PNG/JPG/WebP.

| Langkah | Hasil yang diharapkan |
| --- | --- |
| Branding: pilih warna, unggah logo, Simpan draft | Pratinjau logo muncul; layar TV belum berubah |
| Terbitkan ke TV | TV tiruan menulis tema dan "Logo: terunduh, sha256 cocok" |
| Konten: tambah menu, lalu konten Halaman info dan Wi-Fi | Keduanya muncul di daftar |
| Tambah konten bergambar, terbitkan | TV tiruan menulis daftar menu beserta kontennya |
| Nonaktifkan satu konten, terbitkan | Konten itu hilang dari TV tiruan |
| Hapus menu yang masih berisi konten | Ditolak dengan pesan penjelasan |
| Lihat riwayat, Terbitkan ulang versi lama | TV tiruan kembali ke isi versi itu; muncul "Ada perubahan yang belum terbit" |
| Unggah file bukan gambar yang diberi nama .png | Ditolak: "File bukan gambar yang valid." |
| Masuk sebagai staf | Menu Branding dan Konten tidak tampil |

Gambar tersimpan di folder `data/media`.

## Uji manual (tahap 4)

| Langkah | Hasil yang diharapkan |
| --- | --- |
| Channel TV: impor file `.m3u` | Jumlah kanal masuk dan baris yang dilewati beserta alasannya |
| Tambah sumber IPTV dan HDMI | Muncul di daftar sumber |
| Penugasan "Default semua TV": pilih IPTV, simpan, terbitkan | TV tiruan menulis sumber dan daftar kanal |
| Penugasan "Per model TV": pilih sumber lain, simpan, terbitkan | TV model itu memakai daftar tersebut |
| Penugasan "Per kamar": pilih HDMI, simpan (tanpa terbitkan) | TV tiruan menulis "Sumber khusus kamar" dalam beberapa detik |
| Lepas semua sumber dari kamar, simpan | TV tiruan kembali mengikuti daftar dari config |
| Hapus sumber yang masih ditugaskan | Ditolak dengan penjelasan |

Contoh isi file M3U:

```text
#EXTM3U
#EXTINF:-1 tvg-chno="1" group-title="Nasional",Kanal Contoh
udp://@239.0.0.1:1234
```

## Tes

```powershell
cd server; cargo test
```

Tes memakai `TEST_DATABASE_URL`, menjalankan migrasi sendiri, dan membuat data acak.

## Setelah mengubah API

```powershell
cd server; cargo run --quiet -- openapi | Out-File -Encoding ascii ../openapi/openapi.json
cd ../cms; npm run api
```

Di PowerShell 5.1 cara di atas hanya aman selama dokumennya berisi ASCII. Jika ada karakter
lain, jalankan dari Git Bash: `server/target/debug/stayloka-server.exe openapi > openapi/openapi.json`.

## Aturan untuk kode baru

- Setiap route `/api/v1/properties/{property_id}...` wajib punya baris di `cases()` pada
  `server/tests/tenant_isolation.rs`.
- Route hanya didaftarkan lewat `OpenApiRouter`.
- SQL hanya di file `repo.rs`. Fungsi data properti menerima `TenantScope`.
- Tabel baru: tambahkan haknya di `deploy/grants.sql`.
- Migrasi yang sudah dijalankan tidak diubah; buat file baru.
