-- Kanal dan sumber TV. Harus berjalan di MySQL 8.4 dan MariaDB 10.4.

CREATE TABLE channel_categories (
  id          BINARY(16)  NOT NULL PRIMARY KEY,
  property_id BINARY(16)  NOT NULL,
  name        VARCHAR(60) NOT NULL,
  sort_order  INT         NOT NULL DEFAULT 0,
  created_at  DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at  DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_category_property (property_id, id),
  CONSTRAINT fk_category_property FOREIGN KEY (property_id) REFERENCES properties (id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE channels (
  id            BINARY(16)    NOT NULL PRIMARY KEY,
  property_id   BINARY(16)    NOT NULL,
  category_id   BINARY(16)    NULL,
  number        INT UNSIGNED  NOT NULL,
  name          VARCHAR(120)  NOT NULL,
  logo_media_id BINARY(16)    NULL,
  -- Server tidak pernah membuka alamat ini.
  stream_url    VARCHAR(1000) NOT NULL,
  protocol      VARCHAR(8)    NOT NULL,
  enabled       BOOLEAN       NOT NULL DEFAULT TRUE,
  created_at    DATETIME(3)   NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at    DATETIME(3)   NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_channel_property (property_id, id),
  UNIQUE KEY uq_channel_number (property_id, number),
  CONSTRAINT fk_channel_property FOREIGN KEY (property_id) REFERENCES properties (id),
  CONSTRAINT fk_channel_category FOREIGN KEY (property_id, category_id)
    REFERENCES channel_categories (property_id, id),
  CONSTRAINT fk_channel_logo FOREIGN KEY (property_id, logo_media_id)
    REFERENCES media (property_id, id),
  CONSTRAINT ck_channel_protocol CHECK (protocol IN ('udp', 'hls', 'http'))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE tv_sources (
  id          BINARY(16)  NOT NULL PRIMARY KEY,
  property_id BINARY(16)  NOT NULL,
  mode        VARCHAR(8)  NOT NULL,
  label       VARCHAR(60) NOT NULL,
  config      JSON        NOT NULL,
  enabled     BOOLEAN     NOT NULL DEFAULT TRUE,
  created_at  DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at  DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_source_property (property_id, id),
  CONSTRAINT fk_source_property FOREIGN KEY (property_id) REFERENCES properties (id),
  CONSTRAINT ck_source_mode CHECK (mode IN ('TUNER', 'IPTV', 'HDMI', 'APP'))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE tv_source_assignments (
  id                BINARY(16)  NOT NULL PRIMARY KEY,
  property_id       BINARY(16)  NOT NULL,
  tv_source_id      BINARY(16)  NOT NULL,
  scope             VARCHAR(8)  NOT NULL,
  device_profile_id BINARY(16)  NULL,
  room_id           BINARY(16)  NULL,
  sort_order        INT         NOT NULL DEFAULT 0,
  target_key        BINARY(16)
    GENERATED ALWAYS AS (IFNULL(room_id, IFNULL(device_profile_id, UNHEX(REPEAT('0', 32))))) VIRTUAL,
  created_at        DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at        DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_assignment (property_id, scope, target_key, tv_source_id),
  CONSTRAINT fk_assignment_source FOREIGN KEY (property_id, tv_source_id)
    REFERENCES tv_sources (property_id, id),
  CONSTRAINT fk_assignment_room FOREIGN KEY (property_id, room_id)
    REFERENCES rooms (property_id, id),
  CONSTRAINT fk_assignment_profile FOREIGN KEY (device_profile_id)
    REFERENCES device_profiles (id),
  CONSTRAINT ck_assignment_scope CHECK (
       (scope = 'property' AND room_id IS NULL AND device_profile_id IS NULL)
    OR (scope = 'profile'  AND room_id IS NULL AND device_profile_id IS NOT NULL)
    OR (scope = 'room'     AND room_id IS NOT NULL AND device_profile_id IS NULL))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
