-- Hak user aplikasi, per tabel. Jalankan dengan akun admin database SETELAH migrasi,
-- dan tambahkan baris untuk setiap tabel baru.
-- Tidak memakai GRANT tingkat database karena hak UPDATE/DELETE pada audit_logs
-- tidak bisa dicabut per tabel sesudahnya.
-- Pemakaian: mysql -u root stayloka < deploy/grants.sql

GRANT SELECT, INSERT, UPDATE, DELETE ON organizations TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON properties    TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON subscriptions TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON users         TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON memberships   TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON user_sessions TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT                 ON audit_logs    TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON rooms               TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON stays               TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON device_profiles     TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON devices             TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON device_capabilities TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON device_commands     TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON pairing_requests    TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT                 ON publish_versions    TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON media               TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON themes              TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON menus               TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON contents            TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT                 ON publish_media       TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON channel_categories    TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON channels              TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON tv_sources            TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON tv_source_assignments TO 'stayloka_app'@'localhost', 'stayloka_app'@'127.0.0.1';
