-- Kamar dan perangkat. Harus berjalan di MySQL 8.4 dan MariaDB 10.4.

CREATE TABLE rooms (
  id          BINARY(16)      NOT NULL PRIMARY KEY,
  property_id BINARY(16)      NOT NULL,
  number      VARCHAR(20)     NOT NULL,
  name        VARCHAR(120)    NOT NULL,
  live_rev    BIGINT UNSIGNED NOT NULL DEFAULT 0,
  created_at  DATETIME(3)     NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at  DATETIME(3)     NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_room_number (property_id, number),
  UNIQUE KEY uq_room_property (property_id, id),
  CONSTRAINT fk_room_property FOREIGN KEY (property_id) REFERENCES properties (id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE stays (
  id             BINARY(16)   NOT NULL PRIMARY KEY,
  property_id    BINARY(16)   NOT NULL,
  room_id        BINARY(16)   NOT NULL,
  guest_name     VARCHAR(120) NULL,
  language       CHAR(2)      NOT NULL DEFAULT 'id',
  checked_in_at  DATETIME(3)  NOT NULL,
  checked_out_at DATETIME(3)  NULL,
  active_room_id BINARY(16)
    GENERATED ALWAYS AS (IF(checked_out_at IS NULL, room_id, NULL)) VIRTUAL,
  created_at     DATETIME(3)  NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at     DATETIME(3)  NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_stay_active (active_room_id),
  UNIQUE KEY uq_stay_property (property_id, id),
  KEY ix_stay_room (property_id, room_id),
  CONSTRAINT fk_stay_room FOREIGN KEY (property_id, room_id)
    REFERENCES rooms (property_id, id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- Global: satu baris per merek dan model.
CREATE TABLE device_profiles (
  id             BINARY(16)  NOT NULL PRIMARY KEY,
  brand          VARCHAR(80) NOT NULL,
  model          VARCHAR(80) NOT NULL,
  support_status VARCHAR(16) NOT NULL DEFAULT 'untested',
  capabilities   JSON        NULL,
  created_at     DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at     DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_profile_model (brand, model),
  CONSTRAINT ck_profile_support CHECK (support_status IN ('certified', 'compatible', 'untested'))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE devices (
  id                    BINARY(16)      NOT NULL PRIMARY KEY,
  property_id           BINARY(16)      NOT NULL,
  room_id               BINARY(16)      NOT NULL,
  device_profile_id     BINARY(16)      NULL,
  install_id            BINARY(16)      NOT NULL,
  app_version           VARCHAR(32)     NOT NULL,
  -- NULL sampai TV mengambil token setelah klaim.
  token_hash            BINARY(32)      NULL,
  status                VARCHAR(16)     NOT NULL DEFAULT 'active',
  last_seen_at          DATETIME(3)     NULL,
  applied_publish_no    INT UNSIGNED    NULL,
  applied_property_rev  BIGINT UNSIGNED NULL,
  applied_room_rev      BIGINT UNSIGNED NULL,
  created_at            DATETIME(3)     NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at            DATETIME(3)     NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_device_token (token_hash),
  UNIQUE KEY uq_device_property (property_id, id),
  KEY ix_device_room (property_id, room_id),
  CONSTRAINT fk_device_room FOREIGN KEY (property_id, room_id)
    REFERENCES rooms (property_id, id),
  CONSTRAINT fk_device_profile FOREIGN KEY (device_profile_id) REFERENCES device_profiles (id),
  CONSTRAINT ck_device_status CHECK (status IN ('active', 'revoked'))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- Tanpa property_id: akses selalu lewat devices.
CREATE TABLE device_capabilities (
  device_id   BINARY(16)  NOT NULL,
  capability  VARCHAR(64) NOT NULL,
  value       BOOLEAN     NOT NULL,
  detected_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  PRIMARY KEY (device_id, capability),
  CONSTRAINT fk_capability_device FOREIGN KEY (device_id) REFERENCES devices (id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE device_commands (
  id          BINARY(16)   NOT NULL PRIMARY KEY,
  property_id BINARY(16)   NOT NULL,
  device_id   BINARY(16)   NOT NULL,
  type        VARCHAR(32)  NOT NULL,
  status      VARCHAR(16)  NOT NULL DEFAULT 'pending',
  result      VARCHAR(500) NULL,
  created_at  DATETIME(3)  NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at  DATETIME(3)  NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  done_at     DATETIME(3)  NULL,
  KEY ix_command_device (property_id, device_id, status),
  CONSTRAINT fk_command_device FOREIGN KEY (property_id, device_id)
    REFERENCES devices (property_id, id),
  CONSTRAINT ck_command_type CHECK (type IN ('resync', 'clear_guest_data', 'restart_app')),
  CONSTRAINT ck_command_status CHECK (status IN ('pending', 'delivered', 'done', 'failed'))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE pairing_requests (
  id               BINARY(16)   NOT NULL PRIMARY KEY,
  -- Satu-satunya rahasia yang disimpan apa adanya: berumur 10 menit.
  code             CHAR(6)      NOT NULL,
  poll_secret_hash BINARY(32)   NOT NULL,
  install_id       BINARY(16)   NOT NULL,
  app_version      VARCHAR(32)  NOT NULL,
  hw_info          JSON         NOT NULL,
  hw_brand         VARCHAR(80)  NOT NULL,
  hw_model         VARCHAR(80)  NOT NULL,
  property_id      BINARY(16)   NULL,
  room_id          BINARY(16)   NULL,
  device_id        BINARY(16)   NULL,
  status           VARCHAR(16)  NOT NULL DEFAULT 'waiting',
  expires_at       DATETIME(3)  NOT NULL,
  active_code      CHAR(6)
    GENERATED ALWAYS AS (IF(status = 'waiting', code, NULL)) VIRTUAL,
  created_at       DATETIME(3)  NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at       DATETIME(3)  NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_pairing_active_code (active_code),
  KEY ix_pairing_device (device_id),
  KEY ix_pairing_expiry (status, expires_at),
  CONSTRAINT fk_pairing_room FOREIGN KEY (property_id, room_id)
    REFERENCES rooms (property_id, id),
  CONSTRAINT fk_pairing_device FOREIGN KEY (property_id, device_id)
    REFERENCES devices (property_id, id),
  CONSTRAINT ck_pairing_status CHECK (status IN ('waiting', 'claimed', 'completed', 'expired'))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
