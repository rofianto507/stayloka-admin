-- Tenant dan akses.
-- SQL di sini harus berjalan di MySQL 8.4 dan MariaDB 10.4.
-- ID: UUIDv7 dalam BINARY(16). Waktu: UTC.

CREATE TABLE organizations (
  id          BINARY(16)   NOT NULL PRIMARY KEY,
  name        VARCHAR(160) NOT NULL,
  status      VARCHAR(16)  NOT NULL DEFAULT 'active',
  created_at  DATETIME(3)  NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at  DATETIME(3)  NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  CONSTRAINT ck_org_status CHECK (status IN ('active', 'disabled'))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE properties (
  id                   BINARY(16)      NOT NULL PRIMARY KEY,
  organization_id      BINARY(16)      NOT NULL,
  name                 VARCHAR(160)    NOT NULL,
  type                 VARCHAR(16)     NOT NULL,
  timezone             VARCHAR(64)     NOT NULL DEFAULT 'Asia/Jakarta',
  current_publish_no   INT UNSIGNED    NOT NULL DEFAULT 0,
  live_rev             BIGINT UNSIGNED NOT NULL DEFAULT 0,
  -- Format PHC supaya algo, salt, iterations, dan hash tersimpan dalam satu kolom.
  technician_pin_hash  VARCHAR(255)    NULL,
  created_at           DATETIME(3)     NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at           DATETIME(3)     NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_property_org (organization_id, id),
  CONSTRAINT fk_property_org FOREIGN KEY (organization_id) REFERENCES organizations (id),
  CONSTRAINT ck_property_type CHECK (type IN ('hotel', 'villa', 'resort'))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE subscriptions (
  id           BINARY(16)   NOT NULL PRIMARY KEY,
  property_id  BINARY(16)   NOT NULL,
  plan_code    VARCHAR(32)  NOT NULL,
  tv_quota     INT UNSIGNED NOT NULL,
  starts_on    DATE         NOT NULL,
  ends_on      DATE         NOT NULL,
  status       VARCHAR(16)  NOT NULL,
  created_at   DATETIME(3)  NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at   DATETIME(3)  NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_subscription_property (property_id, id),
  CONSTRAINT fk_subscription_property FOREIGN KEY (property_id) REFERENCES properties (id),
  CONSTRAINT ck_subscription_status CHECK (status IN ('trial', 'active', 'past_due', 'suspended', 'ended')),
  CONSTRAINT ck_subscription_dates CHECK (ends_on >= starts_on)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE users (
  id                 BINARY(16)   NOT NULL PRIMARY KEY,
  email              VARCHAR(254) NOT NULL,
  password_hash      VARCHAR(255) NOT NULL,
  is_platform_admin  BOOLEAN      NOT NULL DEFAULT FALSE,
  status             VARCHAR(16)  NOT NULL DEFAULT 'active',
  created_at         DATETIME(3)  NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at         DATETIME(3)  NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_user_email (email),
  CONSTRAINT ck_user_status CHECK (status IN ('active', 'disabled'))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE memberships (
  id               BINARY(16)  NOT NULL PRIMARY KEY,
  user_id          BINARY(16)  NOT NULL,
  organization_id  BINARY(16)  NOT NULL,
  -- NULL = semua properti milik organisasi.
  property_id      BINARY(16)  NULL,
  property_key     BINARY(16)
    GENERATED ALWAYS AS (IFNULL(property_id, UNHEX(REPEAT('0', 32)))) VIRTUAL,
  role             VARCHAR(16) NOT NULL,
  created_at       DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at       DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_membership (user_id, organization_id, property_key),
  KEY ix_membership_property (organization_id, property_id),
  CONSTRAINT fk_membership_user FOREIGN KEY (user_id) REFERENCES users (id),
  -- FK gabungan di bawah tidak diperiksa saat property_id NULL,
  -- jadi organization_id perlu FK sendiri.
  CONSTRAINT fk_membership_org FOREIGN KEY (organization_id) REFERENCES organizations (id),
  CONSTRAINT fk_membership_property FOREIGN KEY (organization_id, property_id)
    REFERENCES properties (organization_id, id),
  CONSTRAINT ck_membership_role CHECK (role IN ('owner', 'admin', 'staff'))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE user_sessions (
  id          BINARY(16)  NOT NULL PRIMARY KEY,
  user_id     BINARY(16)  NOT NULL,
  token_hash  BINARY(32)  NOT NULL,
  expires_at  DATETIME(3) NOT NULL,
  revoked_at  DATETIME(3) NULL,
  created_at  DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  updated_at  DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  UNIQUE KEY uq_session_token (token_hash),
  KEY ix_session_user (user_id),
  CONSTRAINT fk_session_user FOREIGN KEY (user_id) REFERENCES users (id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- Tanpa FK: catatan audit tetap ada walau entitasnya dihapus.
-- organization_id dan property_id NULL untuk aksi tingkat platform atau akun.
CREATE TABLE audit_logs (
  id               BINARY(16)  NOT NULL PRIMARY KEY,
  organization_id  BINARY(16)  NULL,
  property_id      BINARY(16)  NULL,
  actor_user_id    BINARY(16)  NULL,
  action           VARCHAR(64) NOT NULL,
  entity           VARCHAR(64) NOT NULL,
  entity_id        BINARY(16)  NULL,
  detail           JSON        NULL,
  created_at       DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  KEY ix_audit_property (property_id, created_at),
  CONSTRAINT ck_audit_scope CHECK (property_id IS NULL OR organization_id IS NOT NULL)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
