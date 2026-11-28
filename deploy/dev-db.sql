-- Menyiapkan database pengembangan lokal. Jalankan sekali dengan akun admin database.
-- Ganti GANTI_APP dan GANTI_MIGRATOR lebih dulu; jangan commit hasil gantinya.
-- Hak stayloka_app diberikan per tabel lewat grants.sql setelah migrasi.

CREATE DATABASE stayloka CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;
CREATE DATABASE stayloka_test CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;

CREATE USER 'stayloka_migrator'@'localhost' IDENTIFIED BY 'GANTI_MIGRATOR';
CREATE USER 'stayloka_migrator'@'127.0.0.1' IDENTIFIED BY 'GANTI_MIGRATOR';
CREATE USER 'stayloka_app'@'localhost' IDENTIFIED BY 'GANTI_APP';
CREATE USER 'stayloka_app'@'127.0.0.1' IDENTIFIED BY 'GANTI_APP';

GRANT ALL PRIVILEGES ON stayloka.*      TO 'stayloka_migrator'@'localhost', 'stayloka_migrator'@'127.0.0.1';
GRANT ALL PRIVILEGES ON stayloka_test.* TO 'stayloka_migrator'@'localhost', 'stayloka_migrator'@'127.0.0.1';
