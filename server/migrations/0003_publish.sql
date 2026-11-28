-- Hasil publish. Baris tidak pernah diubah: user aplikasi hanya INSERT dan SELECT.

CREATE TABLE publish_versions (
  id             BINARY(16)   NOT NULL PRIMARY KEY,
  property_id    BINARY(16)   NOT NULL,
  version_no     INT UNSIGNED NOT NULL,
  schema_version INT UNSIGNED NOT NULL,
  snapshot       JSON         NOT NULL,
  -- SHA-256 dari snapshot dalam bentuk JSON dengan kunci terurut.
  checksum       BINARY(32)   NOT NULL,
  published_by   BINARY(16)   NOT NULL,
  published_at   DATETIME(3)  NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_publish_version (property_id, version_no),
  UNIQUE KEY uq_publish_property (property_id, id),
  CONSTRAINT fk_publish_property FOREIGN KEY (property_id) REFERENCES properties (id),
  CONSTRAINT fk_publish_user FOREIGN KEY (published_by) REFERENCES users (id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
