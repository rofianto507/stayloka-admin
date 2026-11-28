-- Media, tema, menu, dan konten (draft). Harus berjalan di MySQL 8.4 dan MariaDB 10.4.

CREATE TABLE media (
  id                BINARY(16)      NOT NULL PRIMARY KEY,
  property_id       BINARY(16)      NOT NULL,
  storage_key       VARCHAR(200)    NOT NULL,
  sha256            BINARY(32)      NULL,
  size_bytes        BIGINT UNSIGNED NOT NULL,
  mime              VARCHAR(64)     NOT NULL,
  width             INT UNSIGNED    NULL,
  height            INT UNSIGNED    NULL,
  status            VARCHAR(16)     NOT NULL DEFAULT 'pending',
  -- Pengganti presigned URL untuk penyimpanan folder lokal.
  upload_token_hash BINARY(32)      NOT NULL,
  upload_expires_at DATETIME(3)     NOT NULL,
  created_at        DATETIME(3)     NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at        DATETIME(3)     NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_media_key (storage_key),
  UNIQUE KEY uq_media_property (property_id, id),
  CONSTRAINT fk_media_property FOREIGN KEY (property_id) REFERENCES properties (id),
  CONSTRAINT ck_media_status CHECK (status IN ('pending', 'ready'))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE themes (
  property_id     BINARY(16)  NOT NULL PRIMARY KEY,
  layout_template VARCHAR(32) NOT NULL,
  colors          JSON        NOT NULL,
  logo_media_id   BINARY(16)  NULL,
  bg_media_id     BINARY(16)  NULL,
  created_at      DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at      DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  CONSTRAINT fk_theme_property FOREIGN KEY (property_id) REFERENCES properties (id),
  CONSTRAINT fk_theme_logo FOREIGN KEY (property_id, logo_media_id)
    REFERENCES media (property_id, id),
  CONSTRAINT fk_theme_background FOREIGN KEY (property_id, bg_media_id)
    REFERENCES media (property_id, id),
  CONSTRAINT ck_theme_template CHECK (layout_template IN ('hotel', 'villa'))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE menus (
  id          BINARY(16)  NOT NULL PRIMARY KEY,
  property_id BINARY(16)  NOT NULL,
  type        VARCHAR(16) NOT NULL,
  label       JSON        NOT NULL,
  sort_order  INT         NOT NULL DEFAULT 0,
  enabled     BOOLEAN     NOT NULL DEFAULT TRUE,
  created_at  DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at  DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_menu_property (property_id, id),
  CONSTRAINT fk_menu_property FOREIGN KEY (property_id) REFERENCES properties (id),
  CONSTRAINT ck_menu_type CHECK (type IN ('info', 'facilities', 'wifi', 'promo', 'apps', 'tv'))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE contents (
  id          BINARY(16)  NOT NULL PRIMARY KEY,
  property_id BINARY(16)  NOT NULL,
  menu_id     BINARY(16)  NULL,
  type        VARCHAR(16) NOT NULL,
  title       JSON        NOT NULL,
  body        JSON        NOT NULL,
  media_id    BINARY(16)  NULL,
  starts_at   DATETIME(3) NULL,
  ends_at     DATETIME(3) NULL,
  sort_order  INT         NOT NULL DEFAULT 0,
  enabled     BOOLEAN     NOT NULL DEFAULT TRUE,
  created_at  DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at  DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_content_property (property_id, id),
  KEY ix_content_menu (property_id, menu_id),
  CONSTRAINT fk_content_property FOREIGN KEY (property_id) REFERENCES properties (id),
  CONSTRAINT fk_content_menu FOREIGN KEY (property_id, menu_id)
    REFERENCES menus (property_id, id),
  CONSTRAINT fk_content_media FOREIGN KEY (property_id, media_id)
    REFERENCES media (property_id, id),
  CONSTRAINT ck_content_type CHECK (type IN
    ('page', 'banner', 'promo', 'facility', 'contact', 'wifi', 'app_shortcut')),
  CONSTRAINT ck_content_schedule CHECK (starts_at IS NULL OR ends_at IS NULL OR ends_at > starts_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- Tanpa property_id: akses selalu lewat publish_versions.
CREATE TABLE publish_media (
  publish_id BINARY(16) NOT NULL,
  media_id   BINARY(16) NOT NULL,
  PRIMARY KEY (publish_id, media_id),
  CONSTRAINT fk_publish_media_version FOREIGN KEY (publish_id) REFERENCES publish_versions (id),
  CONSTRAINT fk_publish_media_media FOREIGN KEY (media_id) REFERENCES media (id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
